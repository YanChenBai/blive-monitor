//! 当前登录的账号。

use serde::Deserialize;

use crate::client::{Client, WEB_API};
use crate::error::ApiError;
use crate::response::image_url;

/// 账号的公开信息。
#[derive(Clone, Deserialize)]
pub struct Account {
    /// 用户 ID。
    #[serde(rename = "mid")]
    pub id: u64,

    /// 昵称。
    #[serde(rename = "uname")]
    pub name: String,

    /// 头像地址。
    #[serde(rename = "face", deserialize_with = "image_url")]
    pub avatar_url: String,
}

impl Client {
    /// 查询当前账号，也用来检查登录有没有过期。
    ///
    /// # Errors
    ///
    /// 没有登录或登录已过期时返回 [`ApiError::NotLoggedIn`]，其余见 [`ApiError`]。
    pub async fn me(&self) -> Result<Account, ApiError> {
        self.credential()?;

        self.get(&format!("{WEB_API}/x/web-interface/nav"), &[])
            .await
    }
}
