//! 弹幕轨道计算
//!
//! 根据画面大小, 行数和字号决定每条弹幕的位置, 只做计算, 不负责绘制

#![forbid(unsafe_code)]

mod track;

pub use track::{Placement, Track, TrackOptions, VisibleItem};
