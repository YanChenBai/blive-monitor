//! 窗格布局
//!
//! 所有窗格共用一组行列线, 任何操作之后都不重叠, 不留缝; 只做计算, 不负责显示

#![forbid(unsafe_code)]

mod geometry;
mod layout;

#[cfg(test)]
mod tests;

pub use geometry::{Area, Axis, Rect, Side};
pub use layout::{Layout, LayoutError, MAX_PANES, Pane, PaneId, Preset};
