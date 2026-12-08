//! 管理 SQLite 连接、结构升级与损坏恢复。

use std::fs;
use std::io;
use std::mem;
use std::path::{self, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, TransactionBehavior, ffi};

use crate::StoreError;

const DATABASE_FILE: &str = "blm.db";
const SCHEMA_VERSION: i32 = 1;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

// 打开和恢复要协调，避免本进程另一个 Store 在移动 WAL 和主文件之间打开数据库。
static DATABASE_OPEN: Mutex<()> = Mutex::new(());

pub(crate) struct Database {
    path: PathBuf,
    state: Mutex<ConnectionState>,
}

impl Database {
    pub(crate) fn open(directory: PathBuf) -> Result<Self, StoreError> {
        let directory =
            path::absolute(directory).map_err(|source| io_error("解析数据目录路径", source))?;
        fs::create_dir_all(&directory).map_err(|source| io_error("创建数据目录", source))?;
        let path = directory.join(DATABASE_FILE);

        let _guard = DATABASE_OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut connection = match Connection::open(&path) {
            Ok(connection) => connection,
            Err(source) => {
                let error = database_error("打开数据库", source);
                if is_corruption(&error) {
                    return Err(StoreError::Corrupted {
                        backup: back_up(&path)?,
                    });
                }

                return Err(error);
            }
        };

        if let Err(error) = initialize(&mut connection) {
            if is_corruption(&error) {
                close_for_backup(connection)?;

                return Err(StoreError::Corrupted {
                    backup: back_up(&path)?,
                });
            }

            return Err(error);
        }

        Ok(Self {
            path,
            state: Mutex::new(ConnectionState::Open(connection)),
        })
    }

    pub(crate) fn run<T>(
        &self,
        operation: &'static str,
        run: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let connection = match &*state {
            ConnectionState::Open(connection) => connection,
            ConnectionState::Corrupted(backup) => {
                return Err(StoreError::Corrupted {
                    backup: backup.clone(),
                });
            }
            ConnectionState::Closed => {
                return Err(io_error(
                    operation,
                    io::Error::other("数据库恢复期间已关闭，请重新打开"),
                ));
            }
        };

        let result = run(connection).map_err(|source| database_error(operation, source));

        if result.as_ref().is_err_and(is_corruption) {
            let _guard = DATABASE_OPEN.lock().unwrap_or_else(PoisonError::into_inner);
            if let ConnectionState::Open(connection) =
                mem::replace(&mut *state, ConnectionState::Closed)
            {
                close_for_backup(connection)?;
                let backup = back_up(&self.path)?;
                *state = ConnectionState::Corrupted(backup.clone());

                return Err(StoreError::Corrupted { backup });
            }
        }

        result
    }
}

pub(crate) fn truncate_wal(connection: &Connection) -> rusqlite::Result<()> {
    let busy: i32 =
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;

    // PRAGMA 通过结果行报告 SQLITE_BUSY，所以查询成功仍可能没有截断 WAL。
    if busy != 0 {
        return Err(rusqlite::Error::SqliteFailure(
            ffi::Error::new(ffi::SQLITE_BUSY),
            None,
        ));
    }

    Ok(())
}

enum ConnectionState {
    Open(Connection),
    Corrupted(PathBuf),
    Closed,
}

fn initialize(connection: &mut Connection) -> Result<(), StoreError> {
    connection
        .busy_timeout(BUSY_TIMEOUT)
        .map_err(|source| database_error("设置数据库忙等待", source))?;
    // 损坏时要原样保存 WAL；关闭连接时不能让 SQLite 回写或删除它。
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .map_err(|source| database_error("设置数据库关闭策略", source))?;

    let version = schema_version(connection)?;
    if version > SCHEMA_VERSION {
        return Err(newer_version(version));
    }

    connection
        .execute_batch("PRAGMA synchronous = FULL; PRAGMA secure_delete = ON;")
        .map_err(|source| database_error("设置数据库写入策略", source))?;

    if version < SCHEMA_VERSION {
        migrate(connection)?;
    }

    let journal_mode: String = connection
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(|source| database_error("启用 WAL", source))?;

    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(database_error(
            "启用 WAL",
            rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_ERROR), None),
        ));
    }

    Ok(())
}

fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|source| database_error("开始数据库升级", source))?;
    // 等待写锁期间另一个连接可能已经升级，须以事务内的版本为准。
    let version = schema_version(&transaction)?;

    if version > SCHEMA_VERSION {
        return Err(newer_version(version));
    }

    for target in (version + 1)..=SCHEMA_VERSION {
        match target {
            1 => transaction
                .execute_batch(
                    "CREATE TABLE documents (name TEXT PRIMARY KEY, value TEXT NOT NULL);
                     CREATE TABLE secrets (name TEXT PRIMARY KEY, value BLOB NOT NULL);",
                )
                .map_err(|source| database_error("创建存储表", source))?,
            _ => {
                return Err(database_error(
                    "选择数据库升级步骤",
                    rusqlite::Error::InvalidQuery,
                ));
            }
        }

        transaction
            .pragma_update(None, "user_version", target)
            .map_err(|source| database_error("更新数据库结构版本", source))?;
    }

    transaction
        .commit()
        .map_err(|source| database_error("提交数据库升级", source))
}

fn schema_version(connection: &Connection) -> Result<i32, StoreError> {
    connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|source| database_error("读取数据库结构版本", source))
}

fn newer_version(found: i32) -> StoreError {
    StoreError::NewerVersion {
        found,
        supported: SCHEMA_VERSION,
    }
}

fn is_corruption(error: &StoreError) -> bool {
    matches!(
        error,
        StoreError::Database { source, .. }
            if matches!(
                source.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            )
    )
}

fn close_for_backup(connection: Connection) -> Result<(), StoreError> {
    // Windows 的 SQLite 文件句柄在关闭前可能阻止改名。
    connection
        .close()
        .map_err(|(_connection, source)| database_error("关闭损坏的数据库", source))
}

fn back_up(path: &Path) -> Result<PathBuf, StoreError> {
    let directory = backup_directory(path)?;
    let backup = directory.join(DATABASE_FILE);
    let mut moved_sidecars = Vec::new();

    let result = (|| -> io::Result<()> {
        // 先移动辅助文件；主文件移动成功后才视为备份完成。
        for extension in ["db-wal", "db-shm"] {
            let original = path.with_extension(extension);
            let destination = backup.with_extension(extension);

            match fs::rename(&original, &destination) {
                Ok(()) => moved_sidecars.push((original, destination)),
                Err(source) if source.kind() == io::ErrorKind::NotFound => {}
                Err(source) => return Err(source),
            }
        }

        fs::rename(path, &backup)
    })();

    if let Err(source) = result {
        for (original, destination) in moved_sidecars.into_iter().rev() {
            fs::rename(destination, original)
                .map_err(|source| io_error("恢复数据库辅助文件的原路径", source))?;
        }

        fs::remove_dir(&directory).map_err(|source| io_error("清理空备份目录", source))?;

        return Err(io_error("移动损坏的数据库文件", source));
    }

    Ok(backup)
}

fn backup_directory(path: &Path) -> Result<PathBuf, StoreError> {
    for index in 1..=u64::MAX {
        let directory = path.with_file_name(format!("{DATABASE_FILE}.corrupt-{index}"));

        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(source) if source.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => return Err(io_error("创建数据库备份目录", source)),
        }
    }

    Err(io_error(
        "分配数据库备份路径",
        io::Error::new(io::ErrorKind::AlreadyExists, "备份路径编号已用尽"),
    ))
}

fn database_error(operation: &'static str, source: rusqlite::Error) -> StoreError {
    StoreError::Database { operation, source }
}

fn io_error(operation: &'static str, source: io::Error) -> StoreError {
    StoreError::Io { operation, source }
}
