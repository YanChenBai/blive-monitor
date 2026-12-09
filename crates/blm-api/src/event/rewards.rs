//! 醒目留言和礼物, 字段都在 `data` 里, 有名字

use std::time::Duration;

use serde_json::Value;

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

/// 解析醒目留言, 缺少字段时返回 `None`
pub(super) fn parse_super_chat(data: &Value) -> Option<SuperChat> {
    let user = data.get("user_info")?;
    let avatar_url = user
        .get("face")
        .and_then(Value::as_str)
        .map(https)
        .unwrap_or_default();

    Some(SuperChat {
        id: data.get("id")?.as_u64()?,
        user_name: string(user, "uname")?,
        avatar_url,
        text: string(data, "message")?,
        price: u32::try_from(data.get("price")?.as_u64()?).ok()?,
        duration: Duration::from_secs(data.get("time").and_then(Value::as_u64).unwrap_or(0)),
    })
}

/// 解析礼物, 缺少字段时返回 `None`
pub(super) fn parse_gift(data: &Value) -> Option<Gift> {
    let action = data
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("投喂")
        .to_owned();
    // 金瓜子礼物要花钱, 银瓜子礼物是免费领的
    let is_paid = data.get("coin_type").and_then(Value::as_str) == Some("gold");

    let image_url = data
        .pointer("/gift_info/img_basic")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(https);

    Some(Gift {
        user_name: string(data, "uname")?,
        action,
        gift_name: string(data, "giftName")?,
        count: u32::try_from(data.get("num")?.as_u64()?).ok()?,
        image_url,
        is_paid,
    })
}

/// 取一个字符串字段
fn string(value: &Value, name: &str) -> Option<String> {
    Some(value.get(name)?.as_str()?.to_owned())
}
