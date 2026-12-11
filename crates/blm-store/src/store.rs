use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::OptionalExtension;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::database::{Database, truncate_wal};
use crate::{Secret, StoreError, secret};

/// 名字的最大长度
const MAX_NAME_LENGTH: usize = 64;

/// 本地数据库的句柄, 克隆后共用同一个连接
#[derive(Clone)]
pub struct Store {
    /// 所有克隆共用同一个连接
    database: Arc<Database>,
}

impl Store {
    /// 打开指定目录中的数据库, 缺少目录或数据库时创建
    ///
    /// # Errors
    ///
    /// 目录或数据库操作可能失败; 数据库版本过新时返回版本错误, 确认损坏并已备份时返回损坏错误
    pub fn open(directory: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let database = Database::open(directory.into())?;

        Ok(Self {
            database: Arc::new(database),
        })
    }

    /// 读取一条 JSON 文档, 条目不存在时返回空值
    ///
    /// # Errors
    ///
    /// 名字无效, 数据库操作失败或该文档无法解码时返回错误
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, StoreError> {
        validate_name(name)?;
        let value: Option<String> = self.database.run("读取 JSON 文档", |connection| {
            let mut statement =
                connection.prepare_cached("SELECT value FROM documents WHERE name = ?1")?;
            statement.query_row([name], |row| row.get(0)).optional()
        })?;

        value
            .map(|value| serde_json::from_str(&value).map_err(StoreError::Decode))
            .transpose()
    }

    /// 写入或替换一条 JSON 文档
    ///
    /// # Errors
    ///
    /// 名字无效, 编码失败或数据库操作失败时返回错误
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StoreError> {
        validate_name(name)?;
        let value = serde_json::to_string(value).map_err(StoreError::Encode)?;

        self.database.run("保存 JSON 文档", |connection| {
            let mut statement = connection.prepare_cached(
                "INSERT INTO documents (name, value) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            )?;
            statement.execute((name, &value))?;

            Ok(())
        })
    }

    /// 删除 JSON 文档, 条目已不存在时也视为成功
    ///
    /// # Errors
    ///
    /// 名字无效或数据库操作失败时返回错误
    pub fn remove(&self, name: &str) -> Result<(), StoreError> {
        validate_name(name)?;

        self.database.run("删除 JSON 文档", |connection| {
            let mut statement =
                connection.prepare_cached("DELETE FROM documents WHERE name = ?1")?;
            statement.execute([name])?;

            Ok(())
        })
    }

    /// 用当前 Windows 用户的 DPAPI 加密字节, 再写入数据库
    ///
    /// # Errors
    ///
    /// 名字无效, 数据库操作失败或系统不支持加密或加密失败时返回错误
    pub fn save_secret(&self, name: &str, secret: &[u8]) -> Result<(), StoreError> {
        validate_name(name)?;
        let ciphertext = secret::encrypt(secret)?;

        self.database.run("保存密文", |connection| {
            let mut statement = connection.prepare_cached(
                "INSERT INTO secrets (name, value) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            )?;
            statement.execute((name, &ciphertext))?;

            Ok(())
        })
    }

    /// 解密并返回敏感数据, 条目不存在时返回空值
    ///
    /// # Errors
    ///
    /// 名字无效, 数据库操作失败, 系统不支持解密或密文无法解密时返回错误
    pub fn load_secret(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        validate_name(name)?;
        let ciphertext: Option<Vec<u8>> = self.database.run("读取密文", |connection| {
            let mut statement =
                connection.prepare_cached("SELECT value FROM secrets WHERE name = ?1")?;
            statement.query_row([name], |row| row.get(0)).optional()
        })?;

        ciphertext
            .map(|bytes| secret::decrypt(&bytes).map(Secret::new))
            .transpose()
    }

    /// 删除密文并截断 WAL, 条目已不存在时仍尝试截断
    ///
    /// # Errors
    ///
    /// 名字无效, 删除失败或 WAL 无法截断时返回错误; 截断失败时删除可能已提交, 重试仍会尝试截断
    pub fn remove_secret(&self, name: &str) -> Result<(), StoreError> {
        validate_name(name)?;

        self.database.run("删除密文并截断 WAL", |connection| {
            let mut statement = connection.prepare_cached("DELETE FROM secrets WHERE name = ?1")?;
            statement.execute([name])?;

            // 删除须先提交, 检查点才能把 secure_delete 清零的页面写回主文件
            truncate_wal(connection)
        })
    }
}

/// 检查名字只包含小写字母, 数字和 `-`
fn validate_name(name: &str) -> Result<(), StoreError> {
    let is_valid = (1..=MAX_NAME_LENGTH).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');

    if !is_valid {
        return Err(StoreError::InvalidName);
    }

    Ok(())
}
