use std::fmt::Write;

use md5::{Digest, Md5};
use serde::Deserialize;

use crate::error::ApiError;
use crate::response::Envelope;

/// 一小时的秒数
const SECONDS_PER_HOUR: u64 = 60 * 60;

/// 一天的秒数
const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;

/// 从两段原始密钥拼成的 64 个字符里, 按顺序取出这些位置
const KEY_ORDER: [usize; 32] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13,
];

/// 导航接口中包含密钥的部分
#[derive(Deserialize)]
pub(crate) struct KeyResponse {
    /// 拼成密钥的两张图片
    wbi_img: KeyImages,
}

/// 密钥藏在两张图片的文件名里
#[derive(Deserialize)]
struct KeyImages {
    /// 前半段所在的图片地址
    img_url: String,

    /// 后半段所在的图片地址
    sub_url: String,
}

impl KeyResponse {
    /// 从导航接口的响应里取出密钥
    pub(crate) fn decode(body: &str) -> Result<String, ApiError> {
        // 没有登录时 code 不为 0, 但密钥仍然有效, 所以不检查 code
        let response: Self = Envelope::parse(body)?.data()?;

        mixin_key(
            file_stem(&response.wbi_img.img_url),
            file_stem(&response.wbi_img.sub_url),
        )
        .ok_or(ApiError::Protocol("签名密钥的长度不对"))
    }
}

/// B 站在北京时间零点更换密钥, 返回时间戳所在的北京日期
pub(crate) fn key_day(timestamp: u64) -> u64 {
    (timestamp + 8 * SECONDS_PER_HOUR) / SECONDS_PER_DAY
}

/// 返回加上时间戳和签名的查询字符串
///
/// 参数值不能含有需要转义的字符
pub(crate) fn sign(params: &[(&str, &str)], timestamp: u64, key: &str) -> String {
    let timestamp = timestamp.to_string();
    let mut params = params.to_vec();
    params.push(("wts", &timestamp));
    params.sort_unstable();

    let mut query = params
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&");

    let digest = Md5::new().chain_update(&query).chain_update(key).finalize();
    query.push_str("&w_rid=");
    for byte in digest {
        // 写入 String 不会失败
        let _ = write!(query, "{byte:02x}");
    }

    query
}

/// 按固定顺序从两段文字里取字符, 太短时返回 `None`
fn mixin_key(image: &str, sub: &str) -> Option<String> {
    let raw = [image.as_bytes(), sub.as_bytes()].concat();

    KEY_ORDER
        .iter()
        .map(|&index| raw.get(index).copied().map(char::from))
        .collect()
}

/// 去掉路径和扩展名的文件名
fn file_stem(url: &str) -> &str {
    let name = url.rsplit('/').next().unwrap_or(url);

    name.split('.').next().unwrap_or(name)
}

#[cfg(test)]
mod tests;
