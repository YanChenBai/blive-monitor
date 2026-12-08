//! 把弹幕连接收到的命令转换成事件。

use serde_json::Value;

const DEFAULT_COLOR: u32 = 0x00FF_FFFF;

/// 直播间里发生的事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEvent {
    /// 收到一条弹幕。
    Danmaku(Danmaku),

    /// 开播，断流后恢复时也可能再次收到。
    LiveStarted,

    /// 下播。
    LiveEnded,

    /// 直播间信息改变。
    RoomChanged {
        /// 新标题。
        title: String,
    },
}

/// 一条弹幕。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Danmaku {
    /// 文字，表情弹幕是表情的名字。
    pub text: String,

    /// 颜色，格式为 `0xRRGGBB`。
    pub color: u32,

    /// 单独的大表情的图片地址。
    pub emoticon_url: Option<String>,

    /// 是不是当前账号发的。
    pub is_self: bool,
}

/// 解析一条命令。不认识或缺少字段时返回 `None`，不影响后面的命令。
///
/// `own_user_id` 是当前账号，没有登录时为 `None`。
pub(crate) fn parse(body: &[u8], own_user_id: Option<u64>) -> Option<LiveEvent> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let command = value.get("cmd")?.as_str()?;

    // 有时会带参数，例如 `DANMU_MSG:4:0:2:2:2:0`
    match command.split(':').next()? {
        "DANMU_MSG" => parse_danmaku(value.get("info")?, own_user_id).map(LiveEvent::Danmaku),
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

/// 弹幕的字段没有名字，只能按位置取。
fn parse_danmaku(info: &Value, own_user_id: Option<u64>) -> Option<Danmaku> {
    let text = info.get(1)?.as_str()?.to_owned();
    let color = info
        .pointer("/0/3")
        .and_then(Value::as_u64)
        .and_then(|color| u32::try_from(color).ok())
        .unwrap_or(DEFAULT_COLOR);

    // 不是表情时，这个位置是字符串 "{}"
    let emoticon_url = info
        .pointer("/0/13/url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(|url| url.replacen("http://", "https://", 1));

    let sender = info.pointer("/2/0").and_then(Value::as_u64);

    Some(Danmaku {
        text,
        color,
        emoticon_url,
        is_self: own_user_id.is_some() && sender == own_user_id,
    })
}

#[cfg(test)]
mod tests;
