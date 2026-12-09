//! B 站接口和直播弹幕协议
//!
//! 只负责请求和解析, 不保存账号, 也不知道界面的存在; 重试和重连由调用方决定

#![forbid(unsafe_code)]

mod account;
mod client;
mod connection;
mod credential;
mod emoticon;
mod error;
mod event;
mod packet;
mod picture;
mod response;
mod room;
mod sending;
mod stream;
mod wbi;

#[cfg(test)]
mod tests;

pub use account::Account;
pub use client::{Client, REFERER, USER_AGENT};
pub use connection::LiveConnection;
pub use credential::Credential;
pub use emoticon::{Emoticon, EmoticonPackage};
pub use error::ApiError;
pub use event::{Danmaku, Gift, InlineEmoticon, LiveEvent, SuperChat};
pub use room::Room;
pub use sending::Message;
pub use stream::{Quality, QualityOption, Streams};
