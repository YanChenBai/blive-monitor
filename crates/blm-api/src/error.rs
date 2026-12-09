use std::error::Error;

use thiserror::Error;

/// 请求 B 站失败的原因
#[derive(Debug, Error)]
pub enum ApiError {
    /// 连不上, 超时, 或服务器返回了失败的状态码
    #[error("连接 B 站失败")]
    Network(#[source] Box<dyn Error + Send + Sync>),

    /// 响应不是预期的格式, 通常是接口改了
    #[error("解析 B 站的响应失败")]
    Decode(#[source] serde_json::Error),

    /// B 站拒绝了请求
    #[error("B 站拒绝了请求：{message}（{code}）")]
    Rejected {
        /// B 站的错误码
        ///
        /// 弹幕被屏蔽时也可能是 0
        code: i64,

        /// B 站给出的原因, 可以直接显示给用户
        message: String,
    },

    /// 没有登录, 或登录已经过期
    #[error("没有登录或登录已过期")]
    NotLoggedIn,

    /// cookie 缺少必要的字段
    #[error("登录信息不完整")]
    InvalidCredential,

    /// 响应或弹幕数据不符合协议
    #[error("B 站返回的数据不符合协议：{0}")]
    Protocol(&'static str),
}

impl From<reqwest::Error> for ApiError {
    fn from(error: reqwest::Error) -> Self {
        // 地址里可能有用户 ID, 不能跟着错误进日志
        Self::Network(Box::new(error.without_url()))
    }
}

impl From<tokio_tungstenite::tungstenite::Error> for ApiError {
    fn from(error: tokio_tungstenite::tungstenite::Error) -> Self {
        Self::Network(Box::new(error))
    }
}

impl From<tokio::time::error::Elapsed> for ApiError {
    fn from(error: tokio::time::error::Elapsed) -> Self {
        Self::Network(Box::new(error))
    }
}
