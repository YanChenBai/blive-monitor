mod rewards;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, SeqAccess, Visitor};
use serde_json::value::RawValue;

pub use self::rewards::{Gift, SuperChat};

/// 没有颜色信息时使用白色
const DEFAULT_COLOR: u32 = 0x00FF_FFFF;

/// 直播间里发生的事
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEvent {
    /// 收到一条弹幕
    Danmaku(Danmaku),

    /// 开播, 断流后恢复时也可能再次收到
    LiveStarted,

    /// 下播
    LiveEnded,

    /// 醒目留言
    SuperChat(SuperChat),

    /// 送礼物
    Gift(Gift),

    /// 直播间信息改变
    RoomChanged {
        /// 新标题
        title: String,
    },
}

/// 一条弹幕
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Danmaku {
    /// 文字, 表情弹幕是表情的名字
    pub text: String,

    /// 颜色, 格式为 `0xRRGGBB`
    pub color: u32,

    /// 单独的大表情的图片地址
    pub emoticon_url: Option<String>,

    /// 文字里夹着的小表情, 文字里用 `code` 表示
    pub inline_emoticons: Vec<InlineEmoticon>,

    /// 是不是当前账号发的
    pub is_self: bool,
}

/// 文字弹幕里夹着的小表情
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineEmoticon {
    /// 文字里代表它的写法, 例如 `[dog]`
    pub code: String,

    /// 图片地址
    pub image_url: String,
}

/// 事件的外壳, 只借用命令名和待解析载荷, 忽略无关命令
#[derive(Deserialize)]
struct EventEnvelope<'a> {
    /// 命令名, 有时会带参数后缀
    cmd: Cow<'a, str>,

    /// 弹幕事件的内容数组
    #[serde(borrow)]
    info: Option<&'a RawValue>,

    /// 礼物, 醒目留言和房间变更的内容
    #[serde(borrow)]
    data: Option<&'a RawValue>,

    /// 旧版房间变更直接放在顶层的标题
    title: Option<String>,
}

/// 房间变更的载荷
#[derive(Deserialize)]
struct RoomChangeData {
    /// 新标题
    title: Option<String>,
}

/// 弹幕的数组载荷, 只保留界面需要的字段
struct RawDanmaku {
    /// 弹幕属性
    meta: DanmakuMeta,

    /// 弹幕文字
    text: String,

    /// 发送者的用户 ID
    sender: Option<u64>,
}

/// 弹幕属性数组 (`info[0]`) 里关心的字段
struct DanmakuMeta {
    /// 颜色, 格式为 `0xRRGGBB`
    color: u32,

    /// 单独的大表情的图片地址
    emoticon_url: Option<String>,

    /// 携带小表情的附加 JSON 字符串
    extra: Option<String>,
}

/// 弹幕大表情槽位 (`info[0][13]`), 不是表情时是字符串 `"{}"`
#[derive(Deserialize)]
#[serde(untagged)]
enum EmoticonSlot {
    /// 表情对象
    Object {
        /// 表情图片地址
        #[serde(default)]
        url: Option<String>,
    },

    /// 非表情时的占位值
    Other(IgnoredAny),
}

/// 弹幕附加槽位 (`info[0][15]`)
#[derive(Deserialize)]
struct ExtraSlot {
    /// 嵌套的 JSON 字符串
    #[serde(default)]
    extra: Option<String>,
}

/// 弹幕发送者数组 (`info[2]`), 只取第一项的用户 ID
struct SenderId(Option<u64>);

/// 附加 JSON 里的小表情映射
#[derive(Deserialize)]
struct ExtraEmoticons {
    /// 按代码索引的小表情, 没有时为 `null`
    #[serde(default)]
    emots: Option<HashMap<String, InlineEmoticonEntry>>,
}

/// 单个小表情对象
#[derive(Deserialize)]
struct InlineEmoticonEntry {
    /// 图片地址
    #[serde(default)]
    url: Option<String>,
}

impl<'de> Deserialize<'de> for RawDanmaku {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RawDanmakuVisitor;

        impl<'de> Visitor<'de> for RawDanmakuVisitor {
            type Value = RawDanmaku;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("弹幕信息数组")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let meta = seq.next_element::<DanmakuMeta>()?.unwrap_or(DanmakuMeta {
                    color: DEFAULT_COLOR,
                    emoticon_url: None,
                    extra: None,
                });
                let text = seq
                    .next_element::<Option<String>>()?
                    .flatten()
                    .ok_or_else(|| de::Error::missing_field("text"))?;
                let sender = seq.next_element::<SenderId>()?.and_then(|id| id.0);

                while seq.next_element::<IgnoredAny>()?.is_some() {}

                Ok(RawDanmaku { meta, text, sender })
            }
        }

        deserializer.deserialize_seq(RawDanmakuVisitor)
    }
}

impl<'de> Deserialize<'de> for DanmakuMeta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;

        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = DanmakuMeta;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("弹幕属性数组")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut color = DEFAULT_COLOR;
                let mut emoticon_url = None;
                let mut extra = None;
                let mut index = 0_usize;

                while let Some(finished) = match index {
                    3 => seq.next_element::<Option<u64>>()?.map(|value| {
                        if let Some(parsed) = value.and_then(|raw| u32::try_from(raw).ok()) {
                            color = parsed;
                        }
                    }),
                    13 => seq.next_element::<EmoticonSlot>()?.map(|slot| {
                        if let EmoticonSlot::Object { url: Some(url) } = slot
                            && !url.is_empty()
                        {
                            emoticon_url = Some(https(&url));
                        }
                    }),
                    15 => seq.next_element::<Option<ExtraSlot>>()?.map(|slot| {
                        extra = slot.and_then(|slot| slot.extra);
                    }),
                    _ => seq.next_element::<IgnoredAny>()?.map(|_| ()),
                } {
                    let () = finished;
                    index += 1;
                }

                Ok(DanmakuMeta {
                    color,
                    emoticon_url,
                    extra,
                })
            }
        }

        deserializer.deserialize_seq(MetaVisitor)
    }
}

impl<'de> Deserialize<'de> for SenderId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SenderVisitor;

        impl<'de> Visitor<'de> for SenderVisitor {
            type Value = SenderId;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("发送者信息数组")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let id = seq.next_element::<Option<u64>>()?.flatten();

                while seq.next_element::<IgnoredAny>()?.is_some() {}

                Ok(SenderId(id))
            }
        }

        deserializer.deserialize_seq(SenderVisitor)
    }
}

/// 解析一条命令
///
/// 不认识或缺少字段时返回 `None`, 不影响后面的命令
///
/// `own_user_id` 是当前账号, 没有登录时为 `None`
pub(crate) fn parse(body: &[u8], own_user_id: Option<u64>) -> Option<LiveEvent> {
    let envelope: EventEnvelope<'_> = serde_json::from_slice(body).ok()?;

    // 有时会带参数, 例如 `DANMU_MSG:4:0:2:2:2:0`
    match envelope.cmd.split(':').next()? {
        "DANMU_MSG" => parse_danmaku(envelope.info?, own_user_id).map(LiveEvent::Danmaku),
        "SUPER_CHAT_MESSAGE" => rewards::parse_super_chat(envelope.data?).map(LiveEvent::SuperChat),
        "SEND_GIFT" => rewards::parse_gift(envelope.data?).map(LiveEvent::Gift),
        "LIVE" => Some(LiveEvent::LiveStarted),
        "PREPARING" => Some(LiveEvent::LiveEnded),
        "ROOM_CHANGE" => {
            // 字段通常在 data 里
            let title = envelope
                .data
                .and_then(|data| serde_json::from_str::<RoomChangeData>(data.get()).ok())
                .and_then(|data| data.title)
                .or(envelope.title)?;

            Some(LiveEvent::RoomChanged { title })
        }
        _ => None,
    }
}

/// 弹幕的字段没有名字, 只能按位置取
fn parse_danmaku(info: &RawValue, own_user_id: Option<u64>) -> Option<Danmaku> {
    let raw: RawDanmaku = serde_json::from_str(info.get()).ok()?;
    let inline_emoticons = raw
        .meta
        .extra
        .as_deref()
        .map(parse_inline_emoticons)
        .unwrap_or_default();

    Some(Danmaku {
        text: raw.text,
        color: raw.meta.color,
        emoticon_url: raw.meta.emoticon_url,
        inline_emoticons,
        is_self: own_user_id.is_some() && raw.sender == own_user_id,
    })
}

/// 小表情在 `extra` 里, `extra` 本身又是一段 JSON 文字
///
/// 没有小表情时 `emots` 是 `null`
fn parse_inline_emoticons(extra: &str) -> Vec<InlineEmoticon> {
    if !extra.contains("emots") {
        return Vec::new();
    }

    let Ok(parsed) = serde_json::from_str::<ExtraEmoticons>(extra) else {
        return Vec::new();
    };
    let Some(emoticons) = parsed.emots else {
        return Vec::new();
    };

    emoticons
        .into_iter()
        .filter_map(|(code, entry)| {
            let url = entry.url?;
            Some(InlineEmoticon {
                code,
                image_url: https(&url),
            })
        })
        .collect()
}

/// 图片服务器都支持 https, 有的事件给的是 http 地址
pub(crate) fn https(url: &str) -> String {
    match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    }
}

#[cfg(test)]
mod tests;
