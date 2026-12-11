use std::collections::VecDeque;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::time::{Instant, Interval, interval_at, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

use crate::client::{Client, LIVE_API, TIMEOUT};
use crate::credential::Credential;
use crate::error::ApiError;
use crate::event::{self, LiveEvent};
use crate::packet;

/// 发送心跳的间隔, 长时间不发会被服务器断开
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// 认证里的协议版本, 3 表示用 brotli 压缩
const PROTOCOL_VERSION: u8 = 3;

/// 一个直播间的弹幕连接, 丢弃后立即断开
///
/// 心跳在 [`next`](Self::next) 里发送, 所以要一直调用它
pub struct LiveConnection {
    /// 底层的 WebSocket
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,

    /// 下一次心跳的定时
    heartbeat: Interval,

    /// 上次心跳之后有没有收到过数据
    has_received: bool,

    /// 当前账号的用户 ID, 用来认出自己发的弹幕
    own_user_id: Option<u64>,

    /// 已经解析, 还没有交给调用方的事件
    events: VecDeque<LiveEvent>,

    /// 复用的弹幕解压缓冲区
    decompress_buffer: Vec<u8>,

    /// 连接已经结束, 不再读取
    is_closed: bool,
}

/// 弹幕服务器的地址和认证用的令牌
#[derive(Deserialize)]
pub(crate) struct Gateway {
    /// 这次连接的认证令牌
    token: String,

    /// 可以连接的服务器, 按优先顺序排列
    host_list: Vec<GatewayHost>,
}

/// 一台弹幕服务器
#[derive(Deserialize)]
struct GatewayHost {
    /// 域名
    host: String,

    /// 加密 WebSocket 的端口
    wss_port: u16,
}

/// 认证包的内容, 字段名由 B 站规定
#[derive(Serialize)]
struct Authentication<'a> {
    /// 用户 ID, 游客为 0
    uid: u64,

    /// 真实房间号
    roomid: u64,

    /// 希望服务器使用的压缩方式
    protover: u8,

    /// 设备标识, 游客必须提供
    buvid: &'a str,

    /// 客户端平台, 固定为 `web`
    platform: &'a str,

    /// 客户端类型, 网页端固定为 2
    r#type: u8,

    /// [`Gateway::token`]
    key: &'a str,
}

/// 服务器对认证的答复
#[derive(Deserialize)]
struct AuthenticationReply {
    /// 0 表示成功
    code: i64,
}

impl Gateway {
    /// 选择第一个 B 站的服务器
    ///
    /// 认证信息会发给它, 所以不接受其他域名
    pub(crate) fn endpoint(&self) -> Result<String, ApiError> {
        self.host_list
            .iter()
            .find(|server| is_bilibili_host(&server.host))
            .map(|server| format!("wss://{}:{}/sub", server.host, server.wss_port))
            .ok_or(ApiError::Protocol("没有可用的弹幕服务器"))
    }
}

impl Client {
    /// 连接直播间的弹幕
    ///
    /// `room_id` 必须是真实房间号
    ///
    /// # Errors
    ///
    /// 被风控时返回 [`ApiError::Rejected`], 连接或认证失败时返回 [`ApiError::Network`] 或 [`ApiError::Protocol`]
    pub async fn connect(&self, room_id: u64) -> Result<LiveConnection, ApiError> {
        let url = format!("{LIVE_API}/xlive/web-room/v1/index/getDanmuInfo");
        let id = room_id.to_string();
        let query = [
            ("id", id.as_str()),
            ("type", "0"),
            ("web_location", "444.8"),
        ];
        let gateway: Gateway = self.get_signed(&url, &query).await?;

        let own_user_id = self.credential().ok().map(Credential::user_id);
        let authentication = serde_json::to_vec(&Authentication {
            uid: own_user_id.unwrap_or(0),
            roomid: room_id,
            protover: PROTOCOL_VERSION,
            buvid: self.device_id().await?,
            platform: "web",
            r#type: 2,
            key: &gateway.token,
        })
        .map_err(ApiError::Decode)?;

        let connecting = LiveConnection::open(gateway.endpoint()?, authentication, own_user_id);
        timeout(TIMEOUT, connecting).await?
    }
}

impl LiveConnection {
    /// 连接服务器并等待认证完成
    async fn open(
        endpoint: String,
        authentication: Vec<u8>,
        own_user_id: Option<u64>,
    ) -> Result<Self, ApiError> {
        let config = WebSocketConfig::default()
            .max_message_size(Some(packet::MAX_BYTES))
            .max_frame_size(Some(packet::MAX_BYTES));
        let (mut socket, _) = connect_async_with_config(endpoint, Some(config), true).await?;

        let authentication = packet::encode(packet::AUTHENTICATE, &authentication)?;
        socket.send(Message::binary(authentication)).await?;

        // 认证成功后服务器要求马上发一次心跳, 所以第一次不等待
        let mut connection = Self {
            socket,
            heartbeat: interval_at(Instant::now(), HEARTBEAT_INTERVAL),
            has_received: true,
            own_user_id,
            events: VecDeque::new(),
            decompress_buffer: Vec::new(),
            is_closed: false,
        };
        connection.wait_until_authenticated().await?;

        Ok(connection)
    }

    /// 等待下一个事件
    ///
    /// 连接正常关闭后返回 `None`
    ///
    /// 返回错误后连接不再可用, 之后都返回 `None`, 由调用方决定何时重连; 中途取消不会丢事件
    pub async fn next(&mut self) -> Option<Result<LiveEvent, ApiError>> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Some(Ok(event));
            }

            if self.is_closed {
                return None;
            }

            if let Err(error) = self.advance().await {
                self.is_closed = true;
                return Some(Err(error));
            }
        }
    }

    /// 收一条消息, 或发一次心跳
    async fn advance(&mut self) -> Result<(), ApiError> {
        tokio::select! {
            message = self.socket.next() => match message.transpose()? {
                Some(Message::Binary(data)) => self.receive(&data),
                Some(Message::Close(_)) | None => {
                    self.is_closed = true;
                    Ok(())
                }
                Some(_) => Ok(()),
            },
            _ = self.heartbeat.tick() => self.send_heartbeat().await,
        }
    }

    /// 解析一条二进制消息, 把事件放进队列
    fn receive(&mut self, data: &[u8]) -> Result<(), ApiError> {
        self.has_received = true;

        let own_user_id = self.own_user_id;
        let events = &mut self.events;
        packet::decode_with(data, &mut self.decompress_buffer, |operation, body| {
            if operation == packet::EVENT {
                events.extend(event::parse(body, own_user_id));
            }
        })
    }

    /// 发送心跳, 整个间隔没有收到数据时返回错误
    async fn send_heartbeat(&mut self) -> Result<(), ApiError> {
        // 每次心跳都有回复, 整个间隔什么都没收到说明网络已经断了, 只是系统还没发现
        if !self.has_received {
            return Err(ApiError::Protocol("弹幕服务器没有回应"));
        }

        self.has_received = false;
        self.socket
            .send(Message::binary(packet::HEARTBEAT_PACKET.as_slice()))
            .await?;

        Ok(())
    }

    /// 读取消息直到收到认证结果
    async fn wait_until_authenticated(&mut self) -> Result<(), ApiError> {
        while let Some(message) = self.socket.next().await.transpose()? {
            let Message::Binary(data) = message else {
                continue;
            };

            let mut reply = None;
            packet::decode_with(&data, &mut self.decompress_buffer, |operation, body| {
                if operation == packet::AUTHENTICATED {
                    reply = Some(serde_json::from_slice::<AuthenticationReply>(body));
                }
            })?;

            match reply.transpose().map_err(ApiError::Decode)? {
                Some(AuthenticationReply { code: 0 }) => return Ok(()),
                Some(_) => break,
                None => {}
            }
        }

        Err(ApiError::Protocol("弹幕服务器拒绝了认证"))
    }
}

/// 是否为 B 站的域名, 并且不含会改变地址含义的字符
fn is_bilibili_host(host: &str) -> bool {
    host.ends_with(".bilibili.com")
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
}
