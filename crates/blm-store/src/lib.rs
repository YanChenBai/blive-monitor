//! 本地数据的读写
//!
//! cookie 用系统加密后保存, 其余数据不包含登录信息; 图片等可以重新下载的数据放在文件缓存里

#![cfg_attr(not(windows), forbid(unsafe_code))]

mod database;
mod error;
mod file_cache;
mod secret;
mod store;

#[cfg(test)]
mod tests;

pub use error::StoreError;
pub use file_cache::FileCache;
pub use secret::Secret;
pub use store::Store;
