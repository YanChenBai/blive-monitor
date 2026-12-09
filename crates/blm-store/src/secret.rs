use std::fmt;
#[cfg(not(windows))]
use std::io;

#[cfg(not(windows))]
use crate::StoreError;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(crate) use self::windows::{decrypt, encrypt};

/// 解密后的敏感数据, 调试输出隐藏其内容
pub struct Secret(Vec<u8>);

impl Secret {
    /// 包装已经解密的数据
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for Secret {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret([hidden])")
    }
}

/// 这个平台没有实现加密, 总是失败
#[cfg(not(windows))]
pub(crate) fn encrypt(_bytes: &[u8]) -> Result<Vec<u8>, StoreError> {
    Err(unsupported("加密数据"))
}

/// 这个平台没有实现解密, 总是失败
#[cfg(not(windows))]
pub(crate) fn decrypt(_bytes: &[u8]) -> Result<Vec<u8>, StoreError> {
    Err(unsupported("解密数据"))
}

/// 平台不支持时的错误
#[cfg(not(windows))]
fn unsupported(operation: &'static str) -> StoreError {
    StoreError::Crypto {
        operation,
        source: io::Error::new(io::ErrorKind::Unsupported, "当前平台不支持 Windows DPAPI"),
    }
}
