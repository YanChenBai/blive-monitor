//! 程序入口：初始化日志，打开主窗口。

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod library;
mod live;
mod main_window;
mod panes;
mod pictures;
mod saved;

use tracing_subscriber::EnvFilter;

fn main() {
    init_logging();

    main_window::run();
}

/// 默认只输出本项目的日志，需要更多时设置 `RUST_LOG`。
fn init_logging() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,blm=info"));

    tracing_subscriber::fmt().with_env_filter(filter).init();
}
