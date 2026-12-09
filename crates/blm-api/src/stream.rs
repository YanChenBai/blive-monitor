use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::client::{Client, LIVE_API};
use crate::error::ApiError;

/// 清晰度编号, 越大越清晰
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Quality(pub u32);

/// 直播间提供的一种清晰度
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualityOption {
    /// 请求直播流时使用的编号
    pub quality: Quality,

    /// B 站给出的名字, 例如"原画"
    pub name: String,
}

/// 一次取流的结果
///
/// 没有开播时 `urls` 为空
#[derive(Clone, PartialEq, Eq)]
pub struct Streams {
    /// 实际得到的清晰度
    ///
    /// 没有权限时会低于请求的
    pub current: Quality,

    /// 可以选择的清晰度, 从高到低
    pub options: Vec<QualityOption>,

    /// 播放地址, 按推荐顺序排列, 有时效
    ///
    /// 播放时要带上 [`USER_AGENT`](crate::USER_AGENT) 和 [`REFERER`](crate::REFERER)
    pub urls: Vec<String>,

    /// 开播时间, Unix 秒
    ///
    /// 没有开播时为 `None`
    pub started_at: Option<u64>,
}

/// 播放地址接口的响应
#[derive(Deserialize)]
pub(crate) struct PlayResponse {
    /// 没有开播时是 0 或负数
    #[serde(default)]
    live_time: i64,

    /// 播放信息, 没有开播时为空
    playurl_info: Option<PlayInfo>,
}

/// 播放信息的外层
#[derive(Deserialize)]
struct PlayInfo {
    /// 各种协议和清晰度的地址
    playurl: PlayUrl,
}

/// 所有可用的流
#[derive(Deserialize)]
struct PlayUrl {
    /// 清晰度编号对应的名字, 包括这个直播间没有的
    #[serde(default)]
    g_qn_desc: Vec<QualityName>,

    /// 按传输协议分组的流
    #[serde(default)]
    stream: Vec<Protocol>,
}

/// 清晰度的名字
#[derive(Deserialize)]
struct QualityName {
    /// 清晰度编号
    qn: u32,

    /// 显示给用户的名字
    desc: String,
}

/// 一种传输协议
#[derive(Deserialize)]
struct Protocol {
    /// `http_stream` 是 FLV, `http_hls` 是 HLS
    protocol_name: String,

    /// 这个协议提供的封装格式
    format: Vec<Format>,
}

/// 一种封装格式
#[derive(Deserialize)]
struct Format {
    /// 这个格式提供的编码
    codec: Vec<Codec>,
}

/// 一种编码和它的地址
#[derive(Deserialize)]
struct Codec {
    /// 编码名, `avc` 是 H.264
    codec_name: String,

    /// 实际返回的清晰度
    current_qn: u32,

    /// 可以请求的清晰度
    accept_qn: Vec<u32>,

    /// 地址里的路径部分
    base_url: String,

    /// 可以使用的服务器
    #[serde(default)]
    url_info: Vec<Host>,

    /// 是否加密, 加密的流不能播放
    drm: Option<bool>,
}

/// 一台流服务器
#[derive(Deserialize)]
struct Host {
    /// 地址的开头, 包括协议和域名
    host: String,

    /// 地址末尾的参数, 包括签名
    extra: String,
}

impl PlayResponse {
    /// 选出可以播放的地址, 按优先顺序排列
    pub(crate) fn into_streams(self) -> Streams {
        let started_at = u64::try_from(self.live_time).ok().filter(|&time| time > 0);
        let Some(info) = self.playurl_info else {
            return Streams {
                current: Quality(0),
                options: Vec::new(),
                urls: Vec::new(),
                started_at,
            };
        };

        let mut codecs: Vec<_> = info
            .playurl
            .stream
            .iter()
            .flat_map(|protocol| {
                let is_flv = protocol.protocol_name == "http_stream";
                protocol
                    .format
                    .iter()
                    .flat_map(|format| &format.codec)
                    .map(move |codec| (is_flv, codec))
            })
            .filter(|(_, codec)| codec.drm != Some(true) && !codec.url_info.is_empty())
            .collect();

        // FLV 延迟比 HLS 低; 同一协议内先用 H.264, 显卡解码的负担最小
        codecs.sort_by_key(|(is_flv, codec)| (!is_flv, codec.codec_name != "avc"));

        // 不同编码得到的清晰度可能不同, 只留和第一个相同的, 备用地址才能随时替换
        let current = codecs.first().map_or(0, |(_, codec)| codec.current_qn);
        let urls = codecs
            .iter()
            .filter(|(_, codec)| codec.current_qn == current)
            .flat_map(|(_, codec)| {
                codec
                    .url_info
                    .iter()
                    .map(|host| format!("{}{}{}", host.host, codec.base_url, host.extra))
            })
            .collect();

        let supported: BTreeSet<_> = codecs
            .iter()
            .flat_map(|(_, codec)| &codec.accept_qn)
            .copied()
            .collect();
        let options = supported
            .into_iter()
            .rev()
            .map(|number| QualityOption {
                quality: Quality(number),
                name: quality_name(&info.playurl.g_qn_desc, number),
            })
            .collect();

        Streams {
            current: Quality(current),
            options,
            urls,
            started_at,
        }
    }
}

impl Client {
    /// 获取直播流
    ///
    /// `room_id` 必须是真实房间号, `quality` 为 `None` 时由 B 站决定
    ///
    /// # Errors
    ///
    /// 直播间不存在或被风控时返回 [`ApiError::Rejected`], 其余见 [`ApiError`]
    pub async fn streams(
        &self,
        room_id: u64,
        quality: Option<Quality>,
    ) -> Result<Streams, ApiError> {
        let url = format!("{LIVE_API}/xlive/web-room/v2/index/getRoomPlayInfo");
        let room_id = room_id.to_string();
        let quality = quality.map_or(0, |quality| quality.0).to_string();
        let query = [
            ("room_id", room_id.as_str()),
            ("qn", &quality),
            ("protocol", "0,1"),
            ("format", "0,1,2"),
            ("codec", "0,1"),
            ("platform", "web"),
            ("ptype", "8"),
        ];
        let response: PlayResponse = self.get(&url, &query).await?;

        Ok(response.into_streams())
    }
}

/// 清晰度的名字, 接口没有给出时用编号代替
fn quality_name(names: &[QualityName], number: u32) -> String {
    names
        .iter()
        .find(|name| name.qn == number)
        .map_or_else(|| number.to_string(), |name| name.desc.clone())
}
