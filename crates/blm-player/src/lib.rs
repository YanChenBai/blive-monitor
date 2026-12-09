//! libmpv 的安全封装, 以及把画面交给 Rune 显示
//!
//! `unsafe` 集中在这个 crate, 公开接口不暴露原始指针; 目前只支持 Windows

mod device;
mod error;
mod mpv;
mod player;
mod video_output;

pub use error::PlayerError;
pub use player::{EndReason, Player, PlayerEvent, PlayerOptions, PlayerStats, Source};
