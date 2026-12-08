//! 登录信息。只保存在内存里，任何输出都不带内容。

use std::fmt;

use crate::error::ApiError;

/// 一个账号的 cookie。
#[derive(Clone)]
pub struct Credential {
    cookie: String,
    csrf: String,
    device_id: Option<String>,
    user_id: u64,
}

impl Credential {
    /// 解析 `名字=值; 名字=值` 形式的 cookie。
    ///
    /// # Errors
    ///
    /// 缺少 `SESSDATA`、`bili_jct` 或 `DedeUserID`，或含有不能放进请求头的字符时，
    /// 返回 [`ApiError::InvalidCredential`]。
    pub fn parse(cookie: &str) -> Result<Self, ApiError> {
        let cookie = cookie.trim();
        let is_header_safe = cookie.bytes().all(|byte| matches!(byte, b' '..=b'~'));
        let value = |name| cookie_value(cookie, name).ok_or(ApiError::InvalidCredential);

        if !is_header_safe {
            return Err(ApiError::InvalidCredential);
        }

        value("SESSDATA")?;
        let csrf = value("bili_jct")?.to_owned();
        let user_id = value("DedeUserID")?
            .parse()
            .map_err(|_| ApiError::InvalidCredential)?;

        Ok(Self {
            csrf,
            user_id,
            device_id: cookie_value(cookie, "buvid3").map(str::to_owned),
            cookie: cookie.to_owned(),
        })
    }

    /// 账号的用户 ID。
    pub fn user_id(&self) -> u64 {
        self.user_id
    }

    pub(crate) fn cookie(&self) -> &str {
        &self.cookie
    }

    pub(crate) fn csrf(&self) -> &str {
        &self.csrf
    }

    /// 登录网页时 B 站分配的设备标识。
    pub(crate) fn device_id(&self) -> Option<&str> {
        self.device_id.as_deref()
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Credential").finish_non_exhaustive()
    }
}

fn cookie_value<'a>(cookie: &'a str, name: &str) -> Option<&'a str> {
    cookie
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, value)| *key == name && !value.is_empty())
        .map(|(_, value)| value)
}
