//! 醒目留言和礼物, 字段都在 `data` 里, 有名字

use std::time::Duration;

use serde::Deserialize;
use serde_json::value::RawValue;

use super::https;

/// 一条醒目留言
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuperChat {
    /// 留言的编号, 同一条留言可能重复推送
    pub id: u64,

    /// 留言的人
    pub user_name: String,

    /// 留言的人的头像地址
    pub avatar_url: String,

    /// 留言内容
    pub text: String,

    /// 价格, 单位是元
    pub price: u32,

    /// B 站让它在直播间置顶多久, 价格越高越久
    pub duration: Duration,
}

/// 一次送礼物
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gift {
    /// 送礼物的人
    pub user_name: String,

    /// 动作, 例如 "投喂"
    pub action: String,

    /// 礼物的名字
    pub gift_name: String,

    /// 送了几个
    pub count: u32,

    /// 礼物的图片地址, 事件里没有带时为空
    pub image_url: Option<String>,

    /// 是否花钱买的, 免费的银瓜子礼物为假
    pub is_paid: bool,
}

/// 醒目留言的原始载荷
#[derive(Deserialize)]
struct RawSuperChat {
    /// 留言编号
    id: u64,

    /// 留言内容
    message: String,

    /// 价格, 单位是元
    price: u32,

    /// 持续秒数
    #[serde(default)]
    time: u64,

    /// 发送者资料
    user_info: SuperChatUser,
}

/// 醒目留言的发送者资料
#[derive(Deserialize)]
struct SuperChatUser {
    /// 昵称
    uname: String,

    /// 头像地址
    #[serde(default)]
    face: Option<String>,
}

/// 礼物的原始载荷
#[derive(Deserialize)]
struct RawGift {
    /// 送礼物的人
    uname: String,

    /// 动作, 例如 "投喂"
    #[serde(default)]
    action: Option<String>,

    /// 礼物的名字
    #[serde(rename = "giftName")]
    gift_name: String,

    /// 送了几个
    num: u32,

    /// 货币类型, 金瓜子为 `"gold"`
    #[serde(default)]
    coin_type: Option<String>,

    /// 礼物附加信息
    #[serde(default)]
    gift_info: Option<RawGiftInfo>,
}

/// 礼物附加信息
#[derive(Deserialize)]
struct RawGiftInfo {
    /// 礼物图标地址
    #[serde(default)]
    img_basic: Option<String>,
}

/// 解析醒目留言, 缺少字段时返回 `None`
pub(super) fn parse_super_chat(data: &RawValue) -> Option<SuperChat> {
    let raw: RawSuperChat = serde_json::from_str(data.get()).ok()?;
    let avatar_url = raw.user_info.face.as_deref().map(https).unwrap_or_default();

    Some(SuperChat {
        id: raw.id,
        user_name: raw.user_info.uname,
        avatar_url,
        text: raw.message,
        price: raw.price,
        duration: Duration::from_secs(raw.time),
    })
}

/// 解析礼物, 缺少字段时返回 `None`
pub(super) fn parse_gift(data: &RawValue) -> Option<Gift> {
    let raw: RawGift = serde_json::from_str(data.get()).ok()?;
    let action = raw.action.unwrap_or_else(|| "投喂".to_owned());
    // 金瓜子礼物要花钱, 银瓜子礼物是免费领的
    let is_paid = raw.coin_type.as_deref() == Some("gold");
    let image_url = raw
        .gift_info
        .and_then(|info| info.img_basic)
        .filter(|url| !url.is_empty())
        .map(|url| https(&url));

    Some(Gift {
        user_name: raw.uname,
        action,
        gift_name: raw.gift_name,
        count: raw.num,
        image_url,
        is_paid,
    })
}
