//! 播放器的错误类型。

use std::path::PathBuf;

/// 播放器启动或播放失败的原因。
#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    /// 找不到或无法加载 libmpv。
    #[error("加载 libmpv 失败（{path}）")]
    Library {
        /// 尝试加载的文件。
        path: PathBuf,

        /// 系统返回的错误。
        #[source]
        source: libloading::Error,
    },

    /// 创建播放线程失败。
    #[error("创建播放线程失败")]
    Thread(#[source] std::io::Error),

    /// libmpv 拒绝了某个操作。
    #[error("{action}失败：{message}")]
    Mpv {
        /// 正在做的事。
        action: &'static str,

        /// libmpv 给出的说明。
        message: String,
    },

    /// 传给 libmpv 的文字里有空字符。
    #[error("传给 libmpv 的文字里有空字符")]
    InvalidText(#[from] std::ffi::NulError),

    /// Windows 图形接口返回错误。
    #[error("{action}失败")]
    Graphics {
        /// 正在做的事。
        action: &'static str,

        /// 系统返回的错误。
        #[source]
        source: windows::core::Error,
    },

    /// 显卡不可用，或者 Rune 的窗口还没准备好。
    #[error("显卡不可用：{0}")]
    Device(String),
}

/// 给 Windows 图形接口的错误补上正在做的事，用在 `map_err` 里。
pub(crate) fn graphics_error(
    action: &'static str,
) -> impl FnOnce(windows::core::Error) -> PlayerError {
    move |source| PlayerError::Graphics { action, source }
}
