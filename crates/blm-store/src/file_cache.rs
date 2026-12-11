//! 按名字存取的文件缓存, 用于图片这类丢了可以重新下载的数据
//!
//! 文件名是名字的散列, 不会把地址等内容写进文件名

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::StoreError;

/// FNV-1a 的初始值
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 的乘数
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// 写到一半的文件的扩展名, 写完后改成正式的名字
const PARTIAL_EXTENSION: &str = "partial";

/// 距离上次更新修改时间超过这个间隔才回写, 避免每次命中缓存都触发磁盘元数据写入
const TOUCH_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// 一个目录里的文件缓存
///
/// 读写都会碰磁盘, 不要在界面线程调用
#[derive(Clone, Debug)]
pub struct FileCache {
    /// 存放缓存文件的目录, 第一次写入时创建
    directory: PathBuf,
}

impl FileCache {
    /// 使用 `directory` 作为缓存目录, 不存在时等第一次写入再创建
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
        }
    }

    /// 读出 `name` 的内容, 没有缓存时返回 `None`
    ///
    /// 读到时把修改时间改成现在, 常用的文件不会被 [`FileCache::prune`] 删掉
    ///
    /// # Errors
    ///
    /// 文件存在但读不出来时返回 [`StoreError::Io`]
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let path = self.path(name);
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(StoreError::Io {
                    operation: "读取缓存文件",
                    source,
                });
            }
        };

        let metadata = file.metadata().ok();
        let capacity = metadata
            .as_ref()
            .and_then(|meta| usize::try_from(meta.len()).ok())
            .unwrap_or(0);
        let mut bytes = Vec::with_capacity(capacity);
        file.read_to_end(&mut bytes)
            .map_err(|source| StoreError::Io {
                operation: "读取缓存文件",
                source,
            })?;
        drop(file);

        let now = SystemTime::now();
        let needs_touch = metadata
            .and_then(|meta| meta.modified().ok())
            .is_some_and(|modified| {
                now.duration_since(modified)
                    .is_ok_and(|age| age >= TOUCH_INTERVAL)
            });
        if needs_touch {
            // 只影响清理的先后, 改不了 (例如文件只读) 时照样返回内容
            let _ = File::options()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_modified(now));
        }

        Ok(Some(bytes))
    }

    /// 保存 `name` 的内容, 已有的会被替换
    ///
    /// 先写到临时文件再改名, 中途退出不会留下不完整的缓存
    ///
    /// # Errors
    ///
    /// 创建目录, 写入或改名失败时返回 [`StoreError::Io`]
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self.path(name);
        let partial = path.with_extension(PARTIAL_EXTENSION);
        if let Err(source) = fs::write(&partial, bytes) {
            if source.kind() != ErrorKind::NotFound {
                return Err(StoreError::Io {
                    operation: "写入缓存文件",
                    source,
                });
            }

            fs::create_dir_all(&self.directory).map_err(|source| StoreError::Io {
                operation: "创建缓存目录",
                source,
            })?;
            fs::write(&partial, bytes).map_err(|source| StoreError::Io {
                operation: "写入缓存文件",
                source,
            })?;
        }

        fs::rename(&partial, &path).map_err(|source| StoreError::Io {
            operation: "保存缓存文件",
            source,
        })
    }

    /// 删掉超过 `max_age` 没有用过的文件, 返回删掉的个数
    ///
    /// 目录不存在时什么也不做; 个别文件删不掉时跳过, 下次再试
    ///
    /// # Errors
    ///
    /// 目录存在但列不出内容时返回 [`StoreError::Io`]
    pub fn prune(&self, max_age: Duration) -> Result<usize, StoreError> {
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
            Err(source) => {
                return Err(StoreError::Io {
                    operation: "列出缓存文件",
                    source,
                });
            }
        };

        let now = SystemTime::now();
        let removed = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                // Windows 上 `DirEntry::metadata` 直接复用目录遍历结果, 不再额外查询文件系统
                let modified = entry.metadata().and_then(|metadata| metadata.modified());
                modified.is_ok_and(|modified| {
                    now.duration_since(modified).is_ok_and(|age| age > max_age)
                })
            })
            .filter(|entry| fs::remove_file(entry.path()).is_ok())
            .count();

        Ok(removed)
    }

    /// `name` 对应的文件路径
    fn path(&self, name: &str) -> PathBuf {
        self.directory
            .join(format!("{:016x}", fnv1a(name.as_bytes())))
    }
}

/// 64 位 FNV-1a 散列
///
/// 标准库的散列不保证不同版本结果一样, 文件名要在升级后仍然对得上
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// 一天
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    #[test]
    fn missing_file_reads_as_none() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(directory.path());
        assert_eq!(cache.read("a").unwrap(), None);
    }

    #[test]
    fn written_bytes_are_read_back() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(&directory.path().join("nested"));
        cache.write("a", b"picture").unwrap();
        assert_eq!(cache.read("a").unwrap().as_deref(), Some(&b"picture"[..]));
    }

    #[test]
    fn different_names_use_different_files() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(directory.path());
        cache.write("a", b"1").unwrap();
        cache.write("b", b"2").unwrap();
        assert_eq!(cache.read("a").unwrap().as_deref(), Some(&b"1"[..]));
    }

    #[test]
    fn prune_removes_files_unused_for_too_long() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(directory.path());
        cache.write("old", b"1").unwrap();
        let old = SystemTime::now() - DAY * 40;
        File::options()
            .write(true)
            .open(cache.path("old"))
            .unwrap()
            .set_modified(old)
            .unwrap();

        cache.prune(DAY * 30).unwrap();
        assert_eq!(cache.read("old").unwrap(), None);
    }

    #[test]
    fn prune_keeps_recent_files() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(directory.path());
        cache.write("new", b"1").unwrap();

        cache.prune(DAY * 30).unwrap();
        assert!(cache.read("new").unwrap().is_some());
    }

    #[test]
    fn prune_without_directory_removes_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let cache = FileCache::new(&directory.path().join("missing"));
        assert_eq!(cache.prune(DAY).unwrap(), 0);
    }
}
