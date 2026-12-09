use std::io;
use std::slice;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

use crate::StoreError;

/// 用当前 Windows 用户的密钥加密
pub(crate) fn encrypt(bytes: &[u8]) -> Result<Vec<u8>, StoreError> {
    let operation = "加密数据";
    let input = input_blob(bytes, operation)?;
    let mut output = OutputBlob::default();

    // SAFETY: 输入借用在同步调用期间有效且只读, 输出由当前线程独占; 只禁止界面提示, DPAPI 因此仍使用默认的当前用户范围
    unsafe {
        CryptProtectData(
            &raw const input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    }
    .map_err(|source| StoreError::Crypto {
        operation,
        source: io::Error::other(source),
    })?;

    output.copy_bytes(operation)
}

/// 解密由同一个 Windows 用户加密的数据
pub(crate) fn decrypt(bytes: &[u8]) -> Result<Vec<u8>, StoreError> {
    let operation = "解密数据";
    let input = input_blob(bytes, operation)?;
    let mut output = OutputBlob::default();

    // SAFETY: 输入借用在同步调用期间有效且只读, 输出由当前线程独占; 不请求描述字符串, 避免额外的系统分配
    unsafe {
        CryptUnprotectData(
            &raw const input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    }
    .map_err(|source| StoreError::Crypto {
        operation,
        source: io::Error::other(source),
    })?;

    output.copy_bytes(operation)
}

/// DPAPI 分配的输出, 丢弃时释放
#[derive(Default)]
struct OutputBlob(CRYPT_INTEGER_BLOB);

impl OutputBlob {
    /// 把输出复制成普通的字节
    fn copy_bytes(&self, operation: &'static str) -> Result<Vec<u8>, StoreError> {
        let length = self.0.cbData as usize;

        if length == 0 {
            return Ok(Vec::new());
        }

        if self.0.pbData.is_null() || length > isize::MAX as usize {
            return Err(StoreError::Crypto {
                operation,
                source: io::Error::new(io::ErrorKind::InvalidData, "DPAPI 返回了无效的缓冲区"),
            });
        }

        // SAFETY: 仅在同步调用成功后读取, DPAPI 已初始化这段缓冲区; 当前线程在持有输出所有权时复制数据, 切片不离开当前函数
        let bytes = unsafe { slice::from_raw_parts(self.0.pbData, length) };

        Ok(bytes.to_vec())
    }
}

impl Drop for OutputBlob {
    fn drop(&mut self) {
        if self.0.pbData.is_null() {
            return;
        }

        let memory = HLOCAL(self.0.pbData.cast());

        // SAFETY: 非空地址来自 DPAPI, 当前线程仍独占该分配, 按契约只释放一次
        // https://learn.microsoft.com/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata
        // 析构时没有调用者可处理释放失败, 且该地址只能交给 LocalFree
        let _ = unsafe { LocalFree(Some(memory)) };
    }
}

/// 把字节包装成 DPAPI 的输入, 返回值只在 `bytes` 有效期间可用
fn input_blob(bytes: &[u8], operation: &'static str) -> Result<CRYPT_INTEGER_BLOB, StoreError> {
    let length = u32::try_from(bytes.len()).map_err(|source| StoreError::Crypto {
        operation,
        source: io::Error::new(io::ErrorKind::InvalidInput, source),
    })?;

    Ok(CRYPT_INTEGER_BLOB {
        cbData: length,
        // DPAPI 的输入缓冲区是只读的, 结构体沿用了输出所需的可写指针类型
        pbData: bytes.as_ptr().cast_mut(),
    })
}
