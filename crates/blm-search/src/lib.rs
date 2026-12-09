//! 文字, 拼音和号码的匹配与排序
//!
//! 只做计算, 搜索的内容由调用方提供

#![forbid(unsafe_code)]

mod index;
mod phonetic;
mod target;

pub use index::{Document, Index};
pub use target::{Target, parse_target};

#[cfg(test)]
mod tests;
