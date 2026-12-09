use std::collections::HashMap;

use blm_api::ApiError;
use rune::{Image, ImageCache, Pixels, Waker};

use crate::background::{Message, Services, Task};

/// 头像的像素边长
///
/// 界面上最大 32, 按三倍缩放留够
const AVATAR_PIXELS: u32 = 96;

/// 表情和礼物图片的像素高度
///
/// 大表情在界面上最高约 50, 按两倍多缩放留够
const IMAGE_PIXELS: u32 = 128;

/// 怎样缩小图片
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// 裁成正方形, 用于头像
    Square,

    /// 按高度缩放, 保持原来的比例, 用于表情和礼物
    KeepRatio,
}

/// 已经请求过的头像
pub(crate) struct Pictures {
    /// 在后台解码并保存图片
    cache: ImageCache,

    /// 以图片地址为键
    pictures: HashMap<String, Picture>,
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
        Self {
            cache: ImageCache::new(waker),
            pictures: HashMap::new(),
        }
    }

    /// 还没有下载过时开始下载
    pub(crate) fn request(&mut self, url: &str, shape: Shape, services: &Services) {
        if url.is_empty() || self.pictures.contains_key(url) {
            return;
        }

        let client = services.client.clone();
        let outbox = services.background.outbox();
        let address = url.to_owned();
        let task = services.background.spawn(async move {
            let result = match shape {
                Shape::Square => client.picture(&address, AVATAR_PIXELS, AVATAR_PIXELS).await,
                Shape::KeepRatio => client.picture_by_height(&address, IMAGE_PIXELS).await,
            };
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
        let mut has_changed = false;

        for picture in self.pictures.values_mut() {
            let Picture::Decoding(image) = picture else {
                continue;
            };
            if !image.is_ready() {
                continue;
            }

            if let Some(error) = image.error() {
                tracing::warn!("解码头像失败：{error}");
            }
            *picture = Picture::Ready(image.clone());
            has_changed = true;
        }

        has_changed
    }

    /// 已经可以显示的头像
    pub(crate) fn get(&self, url: &str) -> Option<&Pixels> {
        match self.pictures.get(url)? {
            Picture::Ready(image) if image.error().is_none() => Some(image.pixels()),
            _ => None,
        }
    }
}
