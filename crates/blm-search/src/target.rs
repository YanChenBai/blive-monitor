/// 完整 BV 号的长度, 包括 `BV`
const VIDEO_NUMBER_LENGTH: usize = 12;

/// 可通过号码直接定位的内容
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// 直播间的房间号或短号
    Room(u64),

    /// 视频的 BV 号, 前缀统一为大写
    Video(String),
}

/// 识别房间号, 直播间链接, BV 号和视频链接
#[must_use]
pub fn parse_target(input: &str) -> Option<Target> {
    let input = input.trim();

    room_number(input)
        .or_else(|| video_number(input))
        .or_else(|| link_target(input))
}

/// 解析全是数字的房间号
fn room_number(input: &str) -> Option<Target> {
    if !input.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    input.parse().ok().map(Target::Room)
}

/// 解析 BV 号, 并把前缀统一成大写
fn video_number(input: &str) -> Option<Target> {
    if input.len() != VIDEO_NUMBER_LENGTH || !input.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }

    let (prefix, payload) = input.split_at_checked("BV".len())?;

    // BV 号的主体区分大小写, 只统一允许混写的前缀
    prefix
        .eq_ignore_ascii_case("BV")
        .then(|| Target::Video(format!("BV{payload}")))
}

/// 解析直播间或视频的链接, 允许省略协议
fn link_target(input: &str) -> Option<Target> {
    // 查询参数和片段也可能包含链接, 不能把其中的协议或斜杠当作当前地址的边界
    let address = input.split(['?', '#']).next()?;
    let address = match address.split_once("://") {
        Some((scheme, address))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            address
        }
        Some(_) => return None,
        None => address,
    };

    let (host, path) = address.split_once('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);

    if host.eq_ignore_ascii_case("live.bilibili.com") {
        return room_number(path.strip_prefix("h5/").unwrap_or(path));
    }

    let video_hosts = ["www.bilibili.com", "bilibili.com", "m.bilibili.com"];
    if video_hosts
        .iter()
        .any(|name| host.eq_ignore_ascii_case(name))
    {
        return video_number(path.strip_prefix("video/")?);
    }

    None
}
