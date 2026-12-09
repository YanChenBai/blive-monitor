//! 极简的 B 站客户端

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
use std::path::Path;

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

/// 默认只输出本项目的日志, 需要更多时设置 `RUST_LOG`
fn init_logging() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,blm=info"));

    tracing_subscriber::fmt().with_env_filter(filter).init();
}
