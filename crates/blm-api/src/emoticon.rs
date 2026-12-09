use serde::{Deserialize, Deserializer};

use crate::client::{Client, LIVE_API};
use crate::error::ApiError;
use crate::response::image_url;

/// 文字表情标识的开头
const TEXT_PREFIX: &str = "emoji_";

/// 一组表情
#[derive(Clone, Deserialize)]
pub struct EmoticonPackage {
    /// 表情包的编号
    #[serde(rename = "pkg_id")]
    pub id: u64,

    /// 表情包的名字
    #[serde(rename = "pkg_name")]
    pub name: String,

    /// 包里的表情
    #[serde(default, deserialize_with = "null_as_empty")]
    pub emoticons: Vec<Emoticon>,

    /// 当前账号最近在这个包里用过的表情, 最近的在前
    #[serde(
        rename = "recently_used_emoticons",
        default,
        deserialize_with = "null_as_empty"
    )]
    pub recently_used: Vec<Emoticon>,

    /// 表情包的封面图片, 用作标签; 没有时为空
    #[serde(rename = "current_cover", default, deserialize_with = "image_url")]
    pub cover_url: String,
}

/// 一个表情
#[derive(Clone, Deserialize)]
pub struct Emoticon {
    /// 发送时使用的标识
    #[serde(rename = "emoticon_unique")]
    pub id: String,

    /// 表情的名字
    #[serde(rename = "emoji")]
    pub name: String,

    /// 图片地址
    #[serde(rename = "url", deserialize_with = "image_url")]
    pub image_url: String,

    /// 当前账号能不能在这个直播间发送
    #[serde(rename = "perm", deserialize_with = "is_available")]
    pub is_available: bool,
}

impl Emoticon {
    /// 是不是文字表情: 发送时把名字 (例如 `[dog]`) 写进弹幕文字, B 站显示时换成图片
    ///
    /// 文字表情的标识以 `emoji_` 开头; 其他的是图片表情, 要单独作为一条表情弹幕发送
    #[must_use]
    pub fn is_text(&self) -> bool {
        self.id.starts_with(TEXT_PREFIX)
    }
}

/// 表情接口 `data` 的内容
#[derive(Deserialize)]
pub(crate) struct EmoticonResponse {
    /// 按表情包分组
    #[serde(default)]
    pub(crate) data: Vec<EmoticonPackage>,
}

impl Client {
    /// 查询当前账号在直播间里的表情, 包括还不能用的
    ///
    /// `room_id` 必须是真实房间号
    ///
    /// # Errors
    ///
    /// 没有登录时返回 [`ApiError::NotLoggedIn`], 其余见 [`ApiError`]
    pub async fn emoticons(&self, room_id: u64) -> Result<Vec<EmoticonPackage>, ApiError> {
        self.credential()?;

        let url = format!("{LIVE_API}/xlive/web-ucenter/v2/emoticon/GetEmoticons");
        let query = [("platform", "pc"), ("room_id", &room_id.to_string())];
        let response: EmoticonResponse = self.get(&url, &query).await?;

        Ok(response.data)
    }
}

/// 没有内容时 B 站可能写成 `null`
fn null_as_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Emoticon>, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// 1 表示当前账号可以使用
fn is_available<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(u8::deserialize(deserializer)? == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 标识为 `id` 的表情
    fn emoticon(id: &str) -> Emoticon {
        Emoticon {
            id: id.to_owned(),
            name: "[dog]".to_owned(),
            image_url: String::new(),
            is_available: true,
        }
    }

    #[test]
    fn emoji_is_sent_as_text() {
        assert!(emoticon("emoji_208").is_text());
    }

    #[test]
    fn sticker_is_sent_as_an_image() {
        assert!(!emoticon("official_109").is_text());
    }
}
