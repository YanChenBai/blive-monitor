use std::ops::Range;

use serde::{Deserialize, Serialize};

/// 相对于目标窗格的一侧
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// 左侧
    Left,

    /// 右侧
    Right,

    /// 上侧
    Up,

    /// 下侧
    Down,
}

impl Side {
    /// 这个方向所在的轴
    pub(crate) const fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }

    /// 是否朝坐标增大的方向
    pub(crate) const fn is_forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// 分隔线移动的轴向
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// 沿水平方向移动分隔线, 调整列宽
    Horizontal,

    /// 沿垂直方向移动分隔线, 调整行高
    Vertical,
}

impl Axis {
    /// 与它垂直的轴
    pub(crate) const fn perpendicular(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// 窗格在共用行列网格中占据的区域
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    /// 起始列, 从零开始
    pub column: u16,

    /// 起始行, 从零开始
    pub row: u16,

    /// 跨越的列数
    pub column_span: u16,

    /// 跨越的行数
    pub row_span: u16,
}

impl Area {
    /// 在一个轴上占用的轨道, 不含结束位置
    pub(crate) fn range(self, axis: Axis) -> Range<usize> {
        let (start, span) = match axis {
            Axis::Horizontal => (self.column, self.column_span),
            Axis::Vertical => (self.row, self.row_span),
        };
        let start = usize::from(start);

        start..start + usize::from(span)
    }

    /// 设置在一个轴上占用的轨道
    pub(crate) fn set_range(&mut self, axis: Axis, range: Range<usize>) {
        // 布局的轨道数始终在 u16 范围内, 区间来自已有轨道或预设
        let start = range.start as u16;
        let span = range.len() as u16;

        match axis {
            Axis::Horizontal => (self.column, self.column_span) = (start, span),
            Axis::Vertical => (self.row, self.row_span) = (start, span),
        }
    }
}

/// 相对于整个布局的矩形, 坐标和尺寸以 0 到 1 的比例表示
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// 左边缘的位置
    pub x: f32,

    /// 上边缘的位置
    pub y: f32,

    /// 宽度
    pub width: f32,

    /// 高度
    pub height: f32,
}
