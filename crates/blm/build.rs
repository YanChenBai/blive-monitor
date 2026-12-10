//! 把 `vendor/mpv/libmpv-2.dll` 复制到编译输出的程序旁边
//!
//! 程序只从自己所在的文件夹加载 libmpv, 这样 debug, release 和直接运行 exe 都能找到

use std::path::{Path, PathBuf};
use std::{env, fs};

/// libmpv 的文件名
const LIBRARY_NAME: &str = "libmpv-2.dll";

fn main() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/mpv")
        .join(LIBRARY_NAME);
    println!("cargo:rerun-if-changed={}", source.display());

    if !source.exists() {
        println!(
            "cargo:warning=没有找到 vendor/mpv/{LIBRARY_NAME}, 编译出的程序不能播放, 见 README"
        );
        return;
    }

    let Some(directory) = program_directory() else {
        println!("cargo:warning=找不到编译输出的目录, 没有复制 {LIBRARY_NAME}");
        return;
    };

    let target = directory.join(LIBRARY_NAME);
    if is_same_file(&source, &target) {
        return;
    }

    // 程序正在运行时文件被占用, 复制失败不影响编译, 旧的文件还能用
    if let Err(error) = fs::copy(&source, &target) {
        println!("cargo:warning=复制 {LIBRARY_NAME} 失败：{error}");
    }
}

/// 程序所在的目录, 即 `target/<profile>`
///
/// Cargo 没有直接给出这个目录; `OUT_DIR` 在它下面的 `build` 里, 旧版是
/// `build/blm-<hash>/out`, 1.100 起是 `build/blm/<hash>/out`, 所以找 `build` 的上一层
fn program_directory() -> Option<PathBuf> {
    let out = PathBuf::from(env::var_os("OUT_DIR")?);
    let build = out
        .ancestors()
        .find(|directory| directory.file_name().is_some_and(|name| name == "build"))?;

    build.parent().map(Path::to_path_buf)
}

/// 大小和修改时间都一样时当作同一个文件, 不用每次复制一百多兆
fn is_same_file(source: &Path, target: &Path) -> bool {
    let (Ok(source), Ok(target)) = (fs::metadata(source), fs::metadata(target)) else {
        return false;
    };
    let is_same_time = match (source.modified(), target.modified()) {
        (Ok(source), Ok(target)) => source <= target,
        _ => false,
    };

    source.len() == target.len() && is_same_time
}
