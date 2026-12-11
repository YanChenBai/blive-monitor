//! 头像, 表情等小图片: 下载, 存到磁盘, 解码

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use blm_api::{ApiError, Client};
use blm_store::FileCache;
use rune::{Image, ImageCache, Pixels, Waker};
use tokio::sync::Semaphore;

use crate::background::{Message, Services, Task};
use crate::saved;

/// 缓存目录在用户数据目录里的位置
const CACHE_DIRECTORY: &str = "cache/pictures";

/// 超过这么久没用过的缓存在启动时删掉
const CACHE_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 头像的像素边长
///
/// 界面上最大 32, 按三倍缩放留够
const AVATAR_PIXELS: u32 = 96;

/// 表情和礼物图片的像素高度
///
/// 大表情在界面上最高约 50, 按两倍多缩放留够
const IMAGE_PIXELS: u32 = 128;

/// 封面的像素大小, 16:9
///
/// 直播间页的卡片最宽约 300, 封面按这个裁剪, 放大一些也不糊
const COVER_PIXELS: (u32, u32) = (480, 270);

/// 同时读取磁盘缓存或下载图片的最大并发数
const MAX_CONCURRENT_LOADS: usize = 12;

/// 内存中最多保留的已解码图片数, 超过后按进入顺序淘汰最早的图片
const MAX_CACHED_PICTURES: usize = 512;

/// 怎样缩小图片
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// 裁成正方形, 用于头像
    Square,

    /// 按高度缩放, 保持原来的比例, 用于表情和礼物
    KeepRatio,

    /// 裁成 16:9, 用于直播间封面
    Cover,
}

/// 已经请求过的头像
pub(crate) struct Pictures {
    /// 在后台解码并保存图片
    cache: ImageCache,

    /// 以图片地址为键
    pictures: HashMap<String, Picture>,

    /// 正在解码的图片地址, 避免 `poll` 每次扫描整张表
    decoding: Vec<String>,

    /// 已就绪图片的进入顺序, 超过上限时淘汰最早的
    ready_order: VecDeque<String>,

    /// 限制并发下载和读盘的信号量
    limiter: Arc<Semaphore>,

    /// 下载过的图片存在磁盘上, 下次启动不用重新下载; 找不到数据目录时为空
    files: Option<FileCache>,

    /// 正在清理过期的缓存, 丢弃时停止
    pruning: Option<Task>,
}

/// 一张头像的进度
enum Picture {
    /// 正在下载
    Downloading {
        /// 丢弃时停止下载
        _task: Task,
    },

    /// 已经下载, 正在解码
    Decoding(Image),

    /// 解码结束, 可能成功也可能失败
    Ready(Image),
}

impl Pictures {
    /// 创建空的缓存, 解码完成时调用 `waker`
    pub(crate) fn new(waker: Waker) -> Self {
        let files = match saved::data_directory() {
            Ok(directory) => Some(FileCache::new(&directory.join(CACHE_DIRECTORY))),
            Err(error) => {
                tracing::warn!("图片不保存到磁盘：{error:#}");
                None
            }
        };

        Self {
            cache: ImageCache::new(waker),
            pictures: HashMap::new(),
            decoding: Vec::new(),
            ready_order: VecDeque::new(),
            limiter: Arc::new(Semaphore::new(MAX_CONCURRENT_LOADS)),
            files,
            pruning: None,
        }
    }

    /// 在后台删掉太久没用过的图片缓存
    pub(crate) fn prune(&mut self, services: &Services) {
        let Some(files) = self.files.clone() else {
            return;
        };

        let task = services.background.spawn(async move {
            let result = tokio::task::spawn_blocking(move || files.prune(CACHE_MAX_AGE)).await;
            match result {
                Ok(Ok(removed)) => tracing::debug!("删掉 {removed} 张过期的图片缓存"),
                Ok(Err(error)) => tracing::warn!("清理图片缓存失败：{error}"),
                Err(error) => tracing::warn!("清理图片缓存的线程出错：{error}"),
            }
        });
        self.pruning = Some(task);
    }

    /// 还没有下载过时开始下载
    pub(crate) fn request(&mut self, url: &str, shape: Shape, services: &Services) {
        if url.is_empty() || self.pictures.contains_key(url) {
            return;
        }

        let client = services.client.clone();
        let files = self.files.clone();
        let limiter = Arc::clone(&self.limiter);
        let outbox = services.background.outbox();
        let address = url.to_owned();
        let task = services.background.spawn(async move {
            let Ok(_permit) = limiter.acquire_owned().await else {
                return;
            };
            let result = load(&client, files, &address, shape).await;
            outbox.send(Message::Picture(address, result));
        });
        self.pictures
            .insert(url.to_owned(), Picture::Downloading { _task: task });
    }

    /// 处理下载结果, 解码在 Rune 的后台线程进行
    pub(crate) fn receive(&mut self, url: String, result: Result<Vec<u8>, ApiError>) {
        match result {
            Ok(bytes) => {
                let image = self.cache.load(bytes);
                self.decoding.push(url.clone());
                self.pictures.insert(url, Picture::Decoding(image));
            }
            Err(error) => {
                // 去掉记录, 下次更新直播间信息时会再试
                tracing::warn!("下载头像失败：{error}");
                self.pictures.remove(&url);
            }
        }
    }

    /// 检查解码进度, 有新图片可以显示时返回 `true`
    pub(crate) fn poll(&mut self) -> bool {
        if self.decoding.is_empty() {
            return false;
        }

        let mut has_changed = false;
        let mut index = 0;

        while index < self.decoding.len() {
            let url = &self.decoding[index];
            let Some(picture) = self.pictures.get_mut(url) else {
                self.decoding.swap_remove(index);
                continue;
            };
            let Picture::Decoding(image) = picture else {
                self.decoding.swap_remove(index);
                continue;
            };
            if !image.is_ready() {
                index += 1;
                continue;
            }

            if let Some(error) = image.error() {
                tracing::warn!("解码头像失败：{error}");
            }
            *picture = Picture::Ready(image.clone());
            let ready_url = self.decoding.swap_remove(index);
            self.ready_order.push_back(ready_url);
            has_changed = true;
        }

        self.evict_excess();

        has_changed
    }

    /// 超出内存上限时按进入顺序淘汰最早解码完成的图片
    fn evict_excess(&mut self) {
        while self.ready_order.len() > MAX_CACHED_PICTURES {
            let Some(oldest) = self.ready_order.pop_front() else {
                break;
            };
            if matches!(self.pictures.get(&oldest), Some(Picture::Ready(_))) {
                self.pictures.remove(&oldest);
            }
        }
    }

    /// 已经可以显示的头像
    pub(crate) fn get(&self, url: &str) -> Option<&Pixels> {
        match self.pictures.get(url)? {
            Picture::Ready(image) if image.error().is_none() => Some(image.pixels()),
            _ => None,
        }
    }
}

/// 先找磁盘缓存, 没有时下载并存起来
async fn load(
    client: &Client,
    files: Option<FileCache>,
    url: &str,
    shape: Shape,
) -> Result<Vec<u8>, ApiError> {
    // 同一个地址按不同形状缩小出来的图片不一样, 分开存
    let name = match shape {
        Shape::Square => format!("{url}#square{AVATAR_PIXELS}"),
        Shape::KeepRatio => format!("{url}#height{IMAGE_PIXELS}"),
        Shape::Cover => format!("{url}#cover{}x{}", COVER_PIXELS.0, COVER_PIXELS.1),
    };

    if let Some(files) = files.clone() {
        let name = name.clone();
        match tokio::task::spawn_blocking(move || files.read(&name)).await {
            Ok(Ok(Some(bytes))) => return Ok(bytes),
            Ok(Ok(None)) => {}
            // 缓存坏了就当作没有, 重新下载会覆盖它
            Ok(Err(error)) => tracing::warn!("读取图片缓存失败：{error}"),
            Err(error) => tracing::warn!("读取图片缓存的线程出错：{error}"),
        }
    }

    let bytes = match shape {
        Shape::Square => client.picture(url, AVATAR_PIXELS, AVATAR_PIXELS).await?,
        Shape::KeepRatio => client.picture_by_height(url, IMAGE_PIXELS).await?,
        Shape::Cover => client.picture(url, COVER_PIXELS.0, COVER_PIXELS.1).await?,
    };

    if let Some(files) = files {
        let copy = bytes.clone();
        // 存不下只是下次要重新下载, 不影响这次显示, 所以不等它写完
        tokio::task::spawn_blocking(move || {
            if let Err(error) = files.write(&name, &copy) {
                tracing::warn!("保存图片缓存失败：{error}");
            }
        });
    }

    Ok(bytes)
}
