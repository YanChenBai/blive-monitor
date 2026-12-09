//! 发送请求，管理登录信息、设备标识和签名密钥。

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use reqwest::header::{ACCEPT, COOKIE, HeaderValue, REFERER as REFERER_HEADER};
use reqwest::redirect::Policy;
use reqwest::{Method, RequestBuilder, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, OnceCell};

use crate::credential::Credential;
use crate::error::ApiError;
use crate::response::decode;
use crate::wbi::{self, KeyResponse};

/// 请求 B 站和播放直播流时使用的 `User-Agent`，不像浏览器的会被拒绝。
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

/// 播放直播流时使用的 `Referer`，缺少时 CDN 会拒绝。
pub const REFERER: &str = "https://live.bilibili.com/";

pub(crate) const WEB_API: &str = "https://api.bilibili.com";
pub(crate) const LIVE_API: &str = "https://api.live.bilibili.com";
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);

/// 签名失效或被风控时的错误码。
const SIGNATURE_REJECTED: [i64; 2] = [-352, -403];

/// 以一个账号或游客身份访问 B 站。克隆后共用连接池和缓存。
#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
}

struct Shared {
    http: reqwest::Client,
    credential: Option<Credential>,
    cookie: Option<HeaderValue>,
    device_id: OnceCell<String>,
    signing_key: Mutex<Option<SigningKey>>,
}

struct SigningKey {
    day: u64,
    value: String,
}

#[derive(Deserialize)]
struct DeviceResponse {
    b_3: String,
}

impl Client {
    /// 创建客户端，`credential` 为 `None` 时以游客身份访问。
    ///
    /// # Errors
    ///
    /// 登录信息不能放进请求头时返回 [`ApiError::InvalidCredential`]，
    /// 系统的 TLS 不可用时返回 [`ApiError::Network`]。
    pub fn new(credential: Option<Credential>) -> Result<Self, ApiError> {
        let cookie = credential
            .as_ref()
            .map(|credential| sensitive_header(credential.cookie()))
            .transpose()?;

        // 不跟随重定向，cookie 就不会被带到别的域名。用到的接口都不重定向。
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .redirect(Policy::none())
            .timeout(TIMEOUT)
            .build()?;

        Ok(Self {
            shared: Arc::new(Shared {
                http,
                credential,
                cookie,
                device_id: OnceCell::new(),
                signing_key: Mutex::new(None),
            }),
        })
    }

    pub(crate) fn credential(&self) -> Result<&Credential, ApiError> {
        self.shared.credential.as_ref().ok_or(ApiError::NotLoggedIn)
    }

    /// 创建带登录信息的请求。`url` 只能用本文件里的两个 B 站域名。
    pub(crate) fn request(&self, method: Method, url: &str) -> RequestBuilder {
        let request = self
            .shared
            .http
            .request(method, url)
            .header(ACCEPT, "application/json")
            .header(REFERER_HEADER, REFERER);

        match &self.shared.cookie {
            Some(cookie) => request.header(COOKIE, cookie),
            None => request,
        }
    }

    /// 创建不带登录信息的请求，用于图片等其他域名。
    pub(crate) fn anonymous(&self, url: Url) -> RequestBuilder {
        self.shared.http.get(url).header(REFERER_HEADER, REFERER)
    }

    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        decode(&fetch(self.request(Method::GET, url).query(query)).await?)
    }

    /// 请求需要签名的接口。参数值不能含有需要转义的字符。
    pub(crate) async fn get_signed<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let url = self.sign(url, query).await?;
        let mut request = self.request(Method::GET, &url);

        // 游客没有 cookie，缺少设备标识会被风控拒绝
        if self.shared.credential.is_none() {
            let cookie = format!("buvid3={}", self.device_id().await?);
            request = request.header(COOKIE, sensitive_header(&cookie)?);
        }

        let result = decode(&fetch(request).await?);
        if matches!(&result, Err(ApiError::Rejected { code, .. }) if SIGNATURE_REJECTED.contains(code))
        {
            // 密钥可能提前换了，下次重新获取
            *self.shared.signing_key.lock().await = None;
        }

        result
    }

    /// 返回带签名的完整地址。
    pub(crate) async fn sign(&self, url: &str, query: &[(&str, &str)]) -> Result<String, ApiError> {
        let timestamp = unix_seconds();
        let key = self.signing_key(wbi::key_day(timestamp)).await?;

        Ok(format!("{url}?{}", wbi::sign(query, timestamp, &key)))
    }

    /// 设备标识。优先用登录时得到的，没有就向 B 站申请一个。
    pub(crate) async fn device_id(&self) -> Result<&str, ApiError> {
        let saved = self
            .shared
            .credential
            .as_ref()
            .and_then(Credential::device_id);
        if let Some(device_id) = saved {
            return Ok(device_id);
        }

        self.shared
            .device_id
            .get_or_try_init(|| async {
                let url = format!("{WEB_API}/x/frontend/finger/spi");
                let response: DeviceResponse = self.get(&url, &[]).await?;

                Ok(response.b_3)
            })
            .await
            .map(String::as_str)
    }

    async fn signing_key(&self, day: u64) -> Result<String, ApiError> {
        // 请求期间一直持有锁，同时打开多个直播间时只获取一次
        let mut cached = self.shared.signing_key.lock().await;
        if let Some(key) = cached.as_ref().filter(|key| key.day == day) {
            return Ok(key.value.clone());
        }

        let url = format!("{WEB_API}/x/web-interface/nav");
        let body = fetch(self.request(Method::GET, &url)).await?;
        let value = KeyResponse::decode(&body)?;
        *cached = Some(SigningKey {
            day,
            value: value.clone(),
        });

        Ok(value)
    }
}

pub(crate) async fn fetch(request: RequestBuilder) -> Result<String, ApiError> {
    Ok(request.send().await?.error_for_status()?.text().await?)
}

pub(crate) fn unix_seconds() -> u64 {
    // 系统时间早于 1970 年时签名必然失败，用 0 让 B 站返回错误即可
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}

fn sensitive_header(value: &str) -> Result<HeaderValue, ApiError> {
    let mut header = HeaderValue::from_str(value).map_err(|_| ApiError::InvalidCredential)?;
    header.set_sensitive(true);

    Ok(header)
}
