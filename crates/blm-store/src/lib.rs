//! 本地数据的读写。
//!
//! cookie 用系统加密后保存，其余数据不包含登录信息。

#![cfg_attr(not(windows), forbid(unsafe_code))]

mod database;
mod error;
mod secret;
mod store;

#[cfg(test)]
mod tests;

pub use error::StoreError;
pub use secret::Secret;
pub use store::Store;
