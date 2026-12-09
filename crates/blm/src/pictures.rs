//! 主播头像的下载和解码。同一个地址只下载一次。

use std::collections::HashMap;

use blm_api::ApiError;
use rune::{Image, ImageCache, Pixels, Waker};

use crate::background::{Message, Services, Task};

/// 头像的像素边长。界面上最大 32，按三倍缩放留够。
const AVATAR_PIXELS: u32 = 96;

pub(crate) struct Pictures {
    cache: ImageCache,
    pictures: HashMap<String, Picture>,
}

enum Picture {
    Downloading {
        /// 丢弃时停止下载。
        _task: Task,
    },
    Decoding(Image),
    Ready(Image),
}

impl Pictures {
    pub(crate) fn new(waker: Waker) -> Self {
        Self {
            cache: ImageCache::new(waker),
            pictures: HashMap::new(),
        }
    }

    /// 还没有下载过时开始下载头像。
    pub(crate) fn request(&mut self, url: &str, services: &Services) {
        if url.is_empty() || self.pictures.contains_key(url) {
            return;
        }

        let client = services.client.clone();
        let outbox = services.background.outbox();
        let address = url.to_owned();
        let task = services.background.spawn(async move {
            let result = client.picture(&address, AVATAR_PIXELS, AVATAR_PIXELS).await;
            outbox.send(Message::Picture(address, result));
        });
        self.pictures
            .insert(url.to_owned(), Picture::Downloading { _task: task });
    }

    /// 处理下载结果，解码在 Rune 的后台线程进行。
    pub(crate) fn receive(&mut self, url: String, result: Result<Vec<u8>, ApiError>) {
        match result {
            Ok(bytes) => {
                let image = self.cache.load(bytes);
                self.pictures.insert(url, Picture::Decoding(image));
            }
            Err(error) => {
                // 去掉记录，下次更新直播间信息时会再试
                tracing::warn!("下载头像失败：{error}");
                self.pictures.remove(&url);
            }
        }
    }

    /// 检查解码进度，有新图片可以显示时返回 `true`。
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

    /// 已经可以显示的头像。
    pub(crate) fn get(&self, url: &str) -> Option<&Pixels> {
        match self.pictures.get(url)? {
            Picture::Ready(image) if image.error().is_none() => Some(image.pixels()),
            _ => None,
        }
    }
}
