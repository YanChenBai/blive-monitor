//! 极简的 B 站客户端

#![forbid(unsafe_code)]
// 不弹出终端窗口; 日志写到数据目录里的文件
#![windows_subsystem = "windows"]

mod accounts;
mod background;
mod library;
mod live;
mod login;
mod main_window;
mod panes;
mod pictures;
mod saved;

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::Mutex;

use tracing_subscriber::EnvFilter;

/// 初始化日志并打开主窗口, 带 [`login::ARGUMENT`] 时只打开登录窗口
fn main() {
    init_logging();

    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().as_deref() != Some(OsStr::new(login::ARGUMENT)) {
        main_window::run();
        return;
    }

    let Some(directory) = arguments.next() else {
        tracing::error!("缺少网页数据目录");
        return;
    };
    if let Err(error) = login::run_window(Path::new(&directory)) {
        tracing::error!("打开登录窗口失败：{error:#}");
    }
}

/// 日志文件的名字
const LOG_FILE: &str = "blm.log";

/// 默认只输出本项目的日志, 需要更多时设置 `RUST_LOG`
///
/// 没有终端, 所以写到数据目录的文件里; 登录窗口是另一个进程, 也追加到同一个文件
fn init_logging() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,blm=info"));
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);

    match open_log() {
        Ok(file) => subscriber.with_writer(Mutex::new(file)).init(),
        // 打不开文件时只能放弃日志, 不影响使用
        Err(_) => subscriber.init(),
    }
}

/// 打开日志文件, 主窗口启动时清空上次的内容
fn open_log() -> anyhow::Result<fs::File> {
    let directory = saved::data_directory()?;
    fs::create_dir_all(&directory)?;

    let is_main = std::env::args_os().nth(1).as_deref() != Some(OsStr::new(login::ARGUMENT));
    let file = OpenOptions::new()
        .create(true)
        .append(!is_main)
        .write(true)
        .truncate(is_main)
        .open(directory.join(LOG_FILE))?;

    Ok(file)
}
