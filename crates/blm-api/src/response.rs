use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeOwned, Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

use crate::error::ApiError;

/// 登录已经失效或没有登录
const NOT_LOGGED_IN: i64 = -101;

/// 响应的外壳
///
/// `data` 先不解析, 因为失败时它的类型和成功时不同
#[derive(Deserialize)]
pub(crate) struct Envelope<'a> {
    /// 0 表示成功
    pub(crate) code: i64,

    /// 新接口的失败原因
    #[serde(default)]
    message: String,

    /// 旧接口的失败原因
    #[serde(default)]
    msg: String,

    /// 还没有解析的内容
    #[serde(borrow)]
    data: Option<&'a RawValue>,
}

impl<'a> Envelope<'a> {
    /// 解析外壳, 不检查是否成功
    pub(crate) fn parse(body: &'a str) -> Result<Self, ApiError> {
        serde_json::from_str(body).map_err(ApiError::Decode)
    }

    /// 旧接口只填 `msg`, 新接口只填 `message`
    pub(crate) fn into_message(self) -> String {
        if self.message.is_empty() {
            self.msg
        } else {
            self.message
        }
    }

    /// 把失败的响应转成错误
    pub(crate) fn check(self) -> Result<Self, ApiError> {
        match self.code {
            0 => Ok(self),
            NOT_LOGGED_IN => Err(ApiError::NotLoggedIn),
            code => Err(ApiError::Rejected {
                code,
                message: self.into_message(),
            }),
        }
    }

    /// 解析 `data`, 没有时当作 `null`
    pub(crate) fn data<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        let data = self.data.map_or("null", RawValue::get);

        serde_json::from_str(data).map_err(ApiError::Decode)
    }
}

/// 解析响应, `code` 不为 0 时返回 B 站给出的原因
pub(crate) fn decode<T: DeserializeOwned>(body: &str) -> Result<T, ApiError> {
    Envelope::parse(body)?.check()?.data()
}

/// 图片地址有的是 `http://` 有的省略协议, 统一成 `https://`
pub(crate) fn image_url<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let url = Option::<String>::deserialize(deserializer)?.unwrap_or_default();

    Ok(match url.strip_prefix("http:").unwrap_or(&url) {
        address if address.starts_with("//") => format!("https:{address}"),
        _ => url,
    })
}

/// 列表为空时, B 站把本该是对象的字段写成 `[]`
pub(crate) fn map_or_empty_list<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    struct MapOrEmptyList<T>(PhantomData<T>);

    impl<'de, T> Visitor<'de> for MapOrEmptyList<T>
    where
        T: DeserializeOwned + Default,
    {
        type Value = T;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("映射对象或空数组")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("期望空数组或对象"));
            }

            Ok(T::default())
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    deserializer.deserialize_any(MapOrEmptyList(PhantomData))
}
