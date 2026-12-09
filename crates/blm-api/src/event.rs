mod rewards;

use serde_json::Value;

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

/// 解析一条命令
///
/// 不认识或缺少字段时返回 `None`, 不影响后面的命令
///
/// `own_user_id` 是当前账号, 没有登录时为 `None`
pub(crate) fn parse(body: &[u8], own_user_id: Option<u64>) -> Option<LiveEvent> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let command = value.get("cmd")?.as_str()?;

    // 有时会带参数, 例如 `DANMU_MSG:4:0:2:2:2:0`
    match command.split(':').next()? {
        "DANMU_MSG" => parse_danmaku(value.get("info")?, own_user_id).map(LiveEvent::Danmaku),
        "SUPER_CHAT_MESSAGE" => {
            rewards::parse_super_chat(value.get("data")?).map(LiveEvent::SuperChat)
        }
        "SEND_GIFT" => rewards::parse_gift(value.get("data")?).map(LiveEvent::Gift),
        "LIVE" => Some(LiveEvent::LiveStarted),
        "PREPARING" => Some(LiveEvent::LiveEnded),
        "ROOM_CHANGE" => {
            // 字段通常在 data 里
            let data = value.get("data").unwrap_or(&value);
            let title = data.get("title")?.as_str()?.to_owned();

            Some(LiveEvent::RoomChanged { title })
        }
        _ => None,
    }
}

/// 弹幕的字段没有名字, 只能按位置取
fn parse_danmaku(info: &Value, own_user_id: Option<u64>) -> Option<Danmaku> {
    let text = info.get(1)?.as_str()?.to_owned();
    let color = info
        .pointer("/0/3")
        .and_then(Value::as_u64)
        .and_then(|color| u32::try_from(color).ok())
        .unwrap_or(DEFAULT_COLOR);

    // 不是表情时, 这个位置是字符串 "{}"
    let emoticon_url = info
        .pointer("/0/13/url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(https);
    let inline_emoticons = info
        .pointer("/0/15/extra")
        .and_then(Value::as_str)
        .map(parse_inline_emoticons)
        .unwrap_or_default();

    let sender = info.pointer("/2/0").and_then(Value::as_u64);

    Some(Danmaku {
        text,
        color,
        emoticon_url,
        inline_emoticons,
        is_self: own_user_id.is_some() && sender == own_user_id,
    })
}

/// 小表情在 `extra` 里, `extra` 本身又是一段 JSON 文字
///
/// 没有小表情时 `emots` 是 `null`
fn parse_inline_emoticons(extra: &str) -> Vec<InlineEmoticon> {
    let Ok(extra) = serde_json::from_str::<Value>(extra) else {
        return Vec::new();
    };
    let Some(emoticons) = extra.get("emots").and_then(Value::as_object) else {
        return Vec::new();
    };

    emoticons
        .iter()
        .filter_map(|(code, emoticon)| {
            let url = emoticon.get("url")?.as_str()?;
            Some(InlineEmoticon {
                code: code.clone(),
                image_url: https(url),
            })
        })
        .collect()
}

/// 图片服务器都支持 https, 有的事件给的是 http 地址
pub(crate) fn https(url: &str) -> String {
    url.replacen("http://", "https://", 1)
}

#[cfg(test)]
mod tests;
