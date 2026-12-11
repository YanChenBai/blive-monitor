use reqwest::Url;

use crate::client::Client;
use crate::error::ApiError;

/// B 站存放图片的域名
const PICTURE_DOMAIN: &str = ".hdslb.com";

impl Client {
    /// 下载图片并由服务器裁剪到指定的像素大小, 返回 WebP 数据
    ///
    /// 不带登录信息
    ///
    /// # Errors
    ///
    /// 不是 B 站图片的地址时返回 [`ApiError::Protocol`], 下载失败时返回 [`ApiError::Network`]
    pub async fn picture(&self, url: &str, width: u32, height: u32) -> Result<Vec<u8>, ApiError> {
        self.thumbnail(url, &format!("{width}w_{height}h_1c")).await
    }

    /// 下载图片并由服务器按高度缩放, 宽度按原来的比例, 返回 WebP 数据
    ///
    /// 用于表情和礼物: 它们不一定是正方形, 裁剪会切掉一部分
    ///
    /// # Errors
    ///
    /// 同 [`Client::picture`]
    pub async fn picture_by_height(&self, url: &str, height: u32) -> Result<Vec<u8>, ApiError> {
        self.thumbnail(url, &format!("{height}h")).await
    }

    /// 按 B 站图片服务的缩放参数下载
    async fn thumbnail(&self, url: &str, resize: &str) -> Result<Vec<u8>, ApiError> {
        let url = thumbnail_url(url, resize)
            .ok_or(ApiError::Protocol("图片地址不在 B 站的图片域名下"))?;
        let response = self.anonymous(url).send().await?.error_for_status()?;

        Ok(Vec::from(response.bytes().await?))
    }
}

/// 换成 https 的缩略图地址, 不是 B 站图片域名时返回 `None`
///
/// `resize` 是图片服务的缩放参数, 例如 `96w_96h_1c`
fn thumbnail_url(url: &str, resize: &str) -> Option<Url> {
    // 有的接口返回省略协议的地址, 有的返回 http 地址, 图片服务器都支持 https
    let rest = ["https://", "http://", "//"]
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))?;
    let mut url = Url::parse(&format!("https://{rest}")).ok()?;
    if !url.host_str()?.ends_with(PICTURE_DOMAIN) {
        return None;
    }

    let path = format!("{}@{resize}.webp", url.path());
    url.set_path(&path);

    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 96 像素的缩略图地址
    fn thumbnail(url: &str) -> Option<String> {
        thumbnail_url(url, "96w_96h_1c").map(String::from)
    }

    #[test]
    fn thumbnail_always_uses_https() {
        let expected = "https://i0.hdslb.com/bfs/face/a.jpg@96w_96h_1c.webp";
        for prefix in ["http://", "https://", "//"] {
            let url = format!("{prefix}i0.hdslb.com/bfs/face/a.jpg");
            assert_eq!(thumbnail(&url).as_deref(), Some(expected));
        }
    }

    #[test]
    fn height_only_thumbnail_keeps_the_aspect_ratio() {
        let url = thumbnail_url("https://i0.hdslb.com/bfs/emote/a.png", "96h").map(String::from);
        assert_eq!(
            url.as_deref(),
            Some("https://i0.hdslb.com/bfs/emote/a.png@96h.webp")
        );
    }

    /// 不能被开头或结尾相似的其他域名骗过
    #[test]
    fn other_domains_are_rejected() {
        for url in [
            "",
            "https://example.com/a.jpg",
            "https://hdslb.com.example.com/a.jpg",
        ] {
            assert_eq!(thumbnail(url), None);
        }
    }
}
