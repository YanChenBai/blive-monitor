use std::fs;
use std::path::Path;

use rusqlite::Connection;

use crate::StoreError;

use super::open_store;

/// 编造的明文, 用来在文件里查找有没有泄漏
const SAMPLE: &[u8] = b"fabricated-test-data-for-dpapi";

/// 数据库主文件和辅助文件里是否出现这些字节
fn database_contains(path: &Path, bytes: &[u8]) -> bool {
    [
        path.to_path_buf(),
        path.with_extension("db-wal"),
        path.with_extension("db-shm"),
    ]
    .iter()
    .filter_map(|path| match fs::read(path) {
        Ok(data) => Some(data),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("无法读取测试数据库：{error}"),
    })
    .any(|data| data.windows(bytes.len()).any(|window| window == bytes))
}

/// 直接从表里读取加密后的数据
fn read_ciphertext(connection: &Connection) -> Vec<u8> {
    connection
        .query_row(
            "SELECT value FROM secrets WHERE name = ?1",
            ["account"],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn secret_round_trips_without_storing_plaintext() {
    let (directory, store) = open_store();
    store.save_secret("account", SAMPLE).unwrap();

    let secret = store.load_secret("account").unwrap().unwrap();

    assert_eq!(secret.as_ref(), SAMPLE);
    assert!(!database_contains(&directory.path().join("blm.db"), SAMPLE));
}

#[test]
fn changed_ciphertext_returns_crypto_error() {
    let (directory, store) = open_store();
    store.save_secret("account", SAMPLE).unwrap();
    let connection = Connection::open(directory.path().join("blm.db")).unwrap();
    let mut ciphertext = read_ciphertext(&connection);
    *ciphertext.last_mut().unwrap() ^= 0x80;
    connection
        .execute(
            "UPDATE secrets SET value = ?1 WHERE name = ?2",
            (&ciphertext, "account"),
        )
        .unwrap();

    assert!(matches!(
        store.load_secret("account"),
        Err(StoreError::Crypto { .. })
    ));
}

/// 删除后, 主文件和 WAL 里都找不到原来的密文
#[test]
fn removing_secret_scrubs_old_ciphertext_from_database_and_wal() {
    let (directory, store) = open_store();
    let path = directory.path().join("blm.db");
    let connection = Connection::open(&path).unwrap();
    store.save_secret("account", SAMPLE).unwrap();
    let ciphertext = read_ciphertext(&connection);
    connection
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            row.get::<_, i32>(0)
        })
        .unwrap();
    assert!(
        fs::read(&path)
            .unwrap()
            .windows(ciphertext.len())
            .any(|window| window == ciphertext)
    );

    store.remove_secret("account").unwrap();

    assert!(store.load_secret("account").unwrap().is_none());
    assert!(!database_contains(&path, &ciphertext));
}

/// 加密数据和普通数据用同一个名字时互不影响
#[test]
fn deleting_secret_preserves_json_with_same_name() {
    let (_directory, store) = open_store();
    store.save("account", &12).unwrap();
    store.save_secret("account", SAMPLE).unwrap();

    store.remove_secret("account").unwrap();

    assert_eq!(store.load::<u32>("account").unwrap(), Some(12));
}
