//! 存储错误保留底层原因，顶层消息不带数据内容。

use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// 本地存储操作失败的原因。
#[derive(Debug, Error)]
pub enum StoreError {
    /// 名字不符合存储规则。
    #[error("无效的存储名称")]
    InvalidName,

    /// 文件系统操作失败。
    #[error("{operation}失败")]
    Io {
        /// 失败的操作。
        operation: &'static str,

        /// 文件系统返回的错误。
        #[source]
        source: io::Error,
    },

    /// 数据无法编码成 JSON。
    #[error("编码 JSON 失败")]
    Encode(#[source] serde_json::Error),

    /// SQLite 操作失败。
    #[error("{operation}失败")]
    Database {
        /// 失败的操作。
        operation: &'static str,

        /// SQLite 返回的错误。
        #[source]
        source: rusqlite::Error,
    },

    /// 单条 JSON 文档无法解码，原数据仍保留。
    #[error("解码 JSON 失败")]
    Decode(#[source] serde_json::Error),

    /// 损坏的数据库已移走，可以重新创建数据库。
    #[error("数据库已损坏，原文件已备份")]
    Corrupted {
        /// 备份目录中的数据库主文件路径。
        backup: PathBuf,
    },

    /// 数据库结构版本高于当前程序支持的版本。
    #[error("数据库版本 {found} 高于当前支持的版本 {supported}")]
    NewerVersion {
        /// 数据库中的结构版本。
        found: i32,

        /// 当前程序支持的结构版本。
        supported: i32,
    },

    /// 加解密失败，或当前平台不支持系统加密。
    #[error("{operation}失败")]
    Crypto {
        /// 失败的操作。
        operation: &'static str,

        /// 系统或输入校验返回的错误。
        #[source]
        source: io::Error,
    },
}
