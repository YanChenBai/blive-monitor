use reqwest::Method;
use serde::Deserialize;

use crate::client::{Client, LIVE_API, fetch, unix_seconds};
use crate::error::ApiError;
use crate::response::Envelope;

/// 要发送的弹幕
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// 文字
    Text(String),

    /// 单独的大表情
    Emoticon {
        /// [`Emoticon::id`](crate::Emoticon::id)
        id: String,
    },
}

/// 当前账号在直播间的发送限制
#[derive(Deserialize)]
pub(crate) struct DanmakuLimit {
    /// 账号的各项限制
    property: Property,
}

/// 按功能分类的限制
#[derive(Deserialize)]
struct Property {
    /// 弹幕的限制
    danmu: DanmakuProperty,
}

/// 弹幕的限制
#[derive(Deserialize)]
struct DanmakuProperty {
    /// 最多多少个字
    length: usize,
}

impl DanmakuLimit {
    /// 一条弹幕最多多少个字
    pub(crate) fn length(&self) -> usize {
        self.property.danmu.length
    }
}

impl Client {
    /// 查询当前账号在直播间里一条弹幕最多多少字
    ///
    /// `room_id` 必须是真实房间号
    ///
    /// # Errors
    ///
    /// 没有登录时返回 [`ApiError::NotLoggedIn`], 其余见 [`ApiError`]
    pub async fn danmaku_limit(&self, room_id: u64) -> Result<usize, ApiError> {
        self.credential()?;

        let url = format!("{LIVE_API}/xlive/web-room/v1/index/getInfoByUser");
        let query = [("room_id", room_id.to_string()), ("from", "0".to_owned())];
        let query = query
            .each_ref()
            .map(|(name, value)| (*name, value.as_str()));
        let limit: DanmakuLimit = self.get_signed(&url, &query).await?;

        Ok(limit.length())
    }

    /// 发送一条弹幕
    ///
    /// `room_id` 必须是真实房间号
    ///
    /// # Errors
    ///
    /// 没有登录时返回 [`ApiError::NotLoggedIn`]; 太长, 太频繁, 被禁言或被屏蔽时返回 [`ApiError::Rejected`], 其余见
    /// [`ApiError`]
    pub async fn send_danmaku(&self, room_id: u64, message: &Message) -> Result<(), ApiError> {
        let csrf = self.credential()?.csrf();
        let (content, kind) = match message {
            Message::Text(text) => (text, "0"),
            Message::Emoticon { id } => (id, "1"),
        };

        let room_id = room_id.to_string();
        let timestamp = unix_seconds().to_string();
        let form = [
            ("roomid", room_id.as_str()),
            ("msg", content),
            ("dm_type", kind),
            ("color", "16777215"),
            ("fontsize", "25"),
            ("mode", "1"),
            ("bubble", "0"),
            ("rnd", &timestamp),
            ("csrf", csrf),
            ("csrf_token", csrf),
        ];
        let url = self.sign(&format!("{LIVE_API}/msg/send"), &[]).await?;
        let body = fetch(self.request(Method::POST, &url).form(&form)).await?;

        check_sent(&body)
    }
}

/// 检查发送结果
///
/// 内容被屏蔽时 `code` 仍是 0, 只在消息里写一个字母, 其他人看不到这条弹幕
pub(crate) fn check_sent(body: &str) -> Result<(), ApiError> {
    let message = Envelope::parse(body)?.check()?.into_message();
    let reason = match message.as_str() {
        "f" | "fire" => "内容被 B 站屏蔽",
        "k" => "内容含有直播间的屏蔽词",
        _ => return Ok(()),
    };

    Err(ApiError::Rejected {
        code: 0,
        message: reason.to_owned(),
    })
}
