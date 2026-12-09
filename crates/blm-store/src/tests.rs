use std::fs;
use std::sync::Barrier;
use std::thread;

use rusqlite::{Connection, ErrorCode};
use tempfile::{TempDir, tempdir};

use crate::{Secret, Store, StoreError};

#[cfg(windows)]
mod windows;

/// 在临时目录里打开数据库, 目录要和它一起保留
fn open_store() -> (TempDir, Store) {
    let directory = tempdir().unwrap();
    let store = Store::open(directory.path()).unwrap();

    (directory, store)
}

#[test]
fn json_round_trips() {
    let (_directory, store) = open_store();
    let data = vec![4, 12];

    store.save("layout-1", &data).unwrap();

    assert_eq!(store.load("layout-1").unwrap(), Some(data));
}

#[test]
fn saved_document_survives_reopen() {
    let (directory, store) = open_store();
    store.save("layout", &12).unwrap();
    drop(store);

    let reopened = Store::open(directory.path()).unwrap();

    assert_eq!(reopened.load("layout").unwrap(), Some(12));
}

#[test]
fn missing_entries_return_none() {
    let (_directory, store) = open_store();

    assert_eq!(store.load::<u32>("missing").unwrap(), None);
    assert!(store.load_secret("missing").unwrap().is_none());
}

/// 读取, 保存和删除都拒绝不合规的名字
#[test]
fn invalid_names_are_rejected_by_all_operations() {
    let (_directory, store) = open_store();
    let too_long = "a".repeat(65);

    for name in ["../x", "", "Upper", "a/b", "a'b", "a b", "中文", &too_long] {
        assert!(matches!(
            store.load::<u32>(name),
            Err(StoreError::InvalidName)
        ));
        assert!(matches!(store.save(name, &0), Err(StoreError::InvalidName)));
        assert!(matches!(store.remove(name), Err(StoreError::InvalidName)));
        assert!(matches!(
            store.load_secret(name),
            Err(StoreError::InvalidName)
        ));
        assert!(matches!(
            store.save_secret(name, b"demo"),
            Err(StoreError::InvalidName)
        ));
        assert!(matches!(
            store.remove_secret(name),
            Err(StoreError::InvalidName)
        ));
    }
}

#[test]
fn name_at_length_limit_is_accepted() {
    let (_directory, store) = open_store();
    let name = "a".repeat(64);

    store.save(&name, &12).unwrap();

    assert_eq!(store.load::<u32>(&name).unwrap(), Some(12));
}

/// 连续损坏两次时各有一份备份, 辅助文件也一起保留
#[test]
fn corrupt_database_and_sidecars_are_backed_up_twice() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("blm.db");
    let mut backups = Vec::new();

    for marker in [0x41, 0x42] {
        let bytes = vec![marker; 4096];
        fs::write(&path, &bytes).unwrap();
        fs::write(path.with_extension("db-wal"), [marker]).unwrap();
        fs::write(path.with_extension("db-shm"), [marker]).unwrap();

        let failure = Store::open(directory.path()).err().unwrap();
        let StoreError::Corrupted { backup } = failure else {
            panic!("未报告损坏备份：{failure}");
        };

        assert!(!path.exists());
        backups.push((backup, bytes, marker));
    }

    for (backup, bytes, marker) in backups {
        assert!(fs::read(&backup).unwrap() == bytes);
        assert_eq!(fs::read(backup.with_extension("db-wal")).unwrap(), [marker]);
        // SQLite 可能在判定损坏前重建共享内存索引, 备份保留检测时生成的辅助文件
        assert!(backup.with_extension("db-shm").is_file());
    }

    let reopened = Store::open(directory.path()).unwrap();

    assert_eq!(reopened.load::<u32>("layout").unwrap(), None);
}

/// 数据库只是被占用时不能当成损坏来备份
#[test]
fn busy_database_is_not_renamed() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("blm.db");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE example (value INTEGER); BEGIN EXCLUSIVE;")
        .unwrap();

    assert!(matches!(
        Store::open(directory.path()),
        Err(StoreError::Database { source, .. })
            if matches!(
                source.sqlite_error_code(),
                Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
            )
    ));
    assert!(path.is_file());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn newer_database_returns_error_without_changing_file() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("blm.db");
    let connection = Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 999).unwrap();
    drop(connection);
    let original = fs::read(&path).unwrap();

    assert!(matches!(
        Store::open(directory.path()),
        Err(StoreError::NewerVersion { .. })
    ));
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

/// 一份数据无效时保留原文, 并且不影响其他数据
#[test]
fn invalid_json_stays_in_database_and_other_documents_are_readable() {
    let (directory, store) = open_store();
    store.save("healthy", &12).unwrap();
    let connection = Connection::open(directory.path().join("blm.db")).unwrap();
    connection
        .execute("INSERT INTO documents VALUES (?1, ?2)", ("damaged", "{"))
        .unwrap();

    assert!(matches!(
        store.load::<u32>("damaged"),
        Err(StoreError::Decode(_))
    ));
    assert_eq!(store.load::<u32>("healthy").unwrap(), Some(12));
    let damaged: String = connection
        .query_row(
            "SELECT value FROM documents WHERE name = ?1",
            ["damaged"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(damaged, "{");
}

/// 多个线程同时保存时, 留下的是其中完整的一份
#[test]
fn concurrent_saves_leave_one_complete_document() {
    let (_directory, store) = open_store();
    let other_store = store.clone();
    let first = vec![11; 4096];
    let second = vec![22; 4096];
    let barrier = Barrier::new(2);

    thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            store.save("layout", &first).unwrap();
        });
        scope.spawn(|| {
            barrier.wait();
            other_store.save("layout", &second).unwrap();
        });
    });

    let saved = store.load::<Vec<u32>>("layout").unwrap().unwrap();

    assert!(saved == first || saved == second);
}

/// 其他连接还没有提交的修改读不到, 放弃后仍是原来的值
#[test]
fn uncommitted_document_update_is_not_visible() {
    let (directory, store) = open_store();
    store.save("layout", &12).unwrap();
    let mut connection = Connection::open(directory.path().join("blm.db")).unwrap();
    let transaction = connection.transaction().unwrap();
    transaction
        .execute(
            "UPDATE documents SET value = ?1 WHERE name = ?2",
            ("20", "layout"),
        )
        .unwrap();

    assert_eq!(store.load::<u32>("layout").unwrap(), Some(12));
    drop(transaction);
    assert_eq!(store.load::<u32>("layout").unwrap(), Some(12));
}

#[test]
fn removed_json_is_absent() {
    let (_directory, store) = open_store();
    store.save("layout", &12).unwrap();

    store.remove("layout").unwrap();
    store.remove("layout").unwrap();

    assert_eq!(store.load::<u32>("layout").unwrap(), None);
}

#[test]
fn secret_debug_hides_plaintext_bytes() {
    let secret = Secret::new(b"fabricated".to_vec());

    assert_eq!(format!("{secret:?}"), "Secret([hidden])");
}

/// 没有实现加密的平台返回错误, 而不是保存明文
#[cfg(not(windows))]
#[test]
fn unsupported_platform_returns_crypto_error_for_secrets() {
    let (directory, store) = open_store();
    assert!(matches!(
        store.save_secret("account", b"demo"),
        Err(StoreError::Crypto { .. })
    ));
    assert!(store.load_secret("account").unwrap().is_none());

    let connection = Connection::open(directory.path().join("blm.db")).unwrap();
    connection
        .execute(
            "INSERT INTO secrets VALUES (?1, ?2)",
            ("account", b"fabricated".as_slice()),
        )
        .unwrap();
    assert!(matches!(
        store.load_secret("account"),
        Err(StoreError::Crypto { .. })
    ));
}
