//! 管理预设、窗格标识和共用轨道；侧向操作与持久化校验各自维护布局不变量。

mod adjacent;
mod storage;

use std::ops::Range;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::geometry::{Area, Axis, Rect, Side};
use storage::StoredLayout;

/// 单个布局允许的窗格上限。
pub const MAX_PANES: usize = 12;

const SPLIT_SNAP_FRACTION: f64 = 0.02;
const MIN_TRACK_FRACTION: f64 = 0.1;
const MAX_TRACKS: usize = u16::MAX as usize;

/// 同一布局内稳定的窗格标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneId(u32);

/// 内置窗格布局。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// 单个窗格。
    One,
    /// 两列两行。
    Four,
    /// 三列两行。
    Six,
    /// 三列三行。
    Nine,
    /// 四列三行。
    Twelve,
    /// 一个大窗格贴左上，右侧和底部共五个小窗格。
    OneLargeFive,
    /// 一个大窗格贴左上，右侧和底部共七个小窗格。
    OneLargeSeven,
    /// 两个大窗格并排在上方，底部四个小窗格。
    TwoLargeFour,
}

/// 带稳定标识的网格区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pane {
    id: PaneId,
    area: Area,
}

impl Pane {
    /// 返回窗格标识。
    pub const fn id(&self) -> PaneId {
        self.id
    }

    /// 返回窗格占据的网格区域。
    pub const fn area(&self) -> Area {
        self.area
    }
}

/// 由共用行列轨道和窗格组成的完整布局。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StoredLayout")]
pub struct Layout {
    columns: Vec<f64>,
    rows: Vec<f64>,
    panes: Vec<Pane>,
    next_id: u64,
}

/// 布局操作失败的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LayoutError {
    /// 窗格数已达上限。
    #[error("切分窗格失败，布局已满")]
    Full,
    /// 找不到指定的窗格。
    #[error("找不到指定的窗格")]
    UnknownPane,
    /// 相邻窗格的位置或占用状态阻止操作。
    #[error("相邻窗格的位置或占用状态阻止操作")]
    Blocked,
    /// 布局必须保留至少一个窗格。
    #[error("不能删除最后一个窗格")]
    LastPane,
    /// 找不到指定的内部分隔线。
    #[error("找不到指定的内部分隔线")]
    UnknownDivider,
    /// 布局数据或操作参数无效。
    #[error("布局数据或操作参数无效")]
    Invalid,
}

impl Layout {
    /// 创建指定的内置布局。
    pub fn preset(preset: Preset) -> Self {
        let (columns, rows, areas) = match preset {
            Preset::One => (1, 1, even_areas(1, 1)),
            Preset::Four => (2, 2, even_areas(2, 2)),
            Preset::Six => (3, 2, even_areas(3, 2)),
            Preset::Nine => (3, 3, even_areas(3, 3)),
            Preset::Twelve => (4, 3, even_areas(4, 3)),
            Preset::OneLargeFive => (3, 3, one_large_areas(3)),
            Preset::OneLargeSeven => (4, 4, one_large_areas(4)),
            Preset::TwoLargeFour => {
                let mut areas = vec![area(0, 0, 2, 2), area(2, 0, 2, 2)];
                areas.extend((0..4).map(|column| area(column, 2, 1, 1)));
                (4, 3, areas)
            }
        };
        let next_id = areas.len() as u64;
        let panes = areas
            .into_iter()
            .enumerate()
            .map(|(index, area)| Pane {
                id: PaneId(index as u32),
                area,
            })
            .collect();

        Self {
            columns: vec![1.0; columns],
            rows: vec![1.0; rows],
            panes,
            next_id,
        }
    }

    /// 返回所有窗格，切分生成的窗格追加在末尾。
    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    /// 返回窗格的归一化矩形，标识不存在时返回 `None`。
    pub fn rect(&self, pane: PaneId) -> Option<Rect> {
        let area = self.pane(pane).ok()?.area;
        let (x, width) = track_fraction(&self.columns, area.range(Axis::Horizontal));
        let (y, height) = track_fraction(&self.rows, area.range(Axis::Vertical));

        Some(Rect {
            x: x as f32,
            y: y as f32,
            width: width as f32,
            height: height as f32,
        })
    }

    /// 在指定一侧切出新窗格，并返回其标识。
    ///
    /// # Errors
    ///
    /// 布局已满时返回 `Full`，找不到目标时返回 `UnknownPane`。
    /// 轨道、尺寸精度或标识达到表示上限时返回 `Invalid`。
    pub fn split(&mut self, pane: PaneId, side: Side) -> Result<PaneId, LayoutError> {
        if self.panes.len() >= MAX_PANES {
            return Err(LayoutError::Full);
        }

        let index = self.pane_index(pane)?;
        let id = PaneId(u32::try_from(self.next_id).map_err(|_| LayoutError::Invalid)?);
        let axis = side.axis();
        let range = self.panes[index].area.range(axis);
        let line = self.split_line(axis, range)?;

        let mut created = self.panes[index].area;
        let range = created.range(axis);
        let (before, after) = (range.start..line, line..range.end);
        let (kept_range, new_range) = if side.is_forward() {
            (before, after)
        } else {
            (after, before)
        };

        self.panes[index].area.set_range(axis, kept_range);
        created.set_range(axis, new_range);
        self.panes.push(Pane { id, area: created });
        self.next_id += 1;

        Ok(id)
    }

    /// 移动从零开始编号的内部分隔线，位移是整个轴长的比例。
    ///
    /// 轨道尺寸的目标下限为轴长的 10%。切分已产生的更窄轨道可增大。
    ///
    /// # Errors
    ///
    /// 位移为非有限数时返回 `Invalid`，分隔线不存在时返回 `UnknownDivider`。
    pub fn move_divider(
        &mut self,
        axis: Axis,
        index: usize,
        delta: f32,
    ) -> Result<(), LayoutError> {
        if !delta.is_finite() {
            return Err(LayoutError::Invalid);
        }

        let tracks = self.tracks_mut(axis);
        let total: f64 = tracks.iter().sum();
        let Some([before, after, ..]) = tracks.get_mut(index..) else {
            return Err(LayoutError::UnknownDivider);
        };

        // 切分可以产生窄轨道，拖动时不能为了强制满足下限而挤小另一条轨道。
        let minimum = (total * MIN_TRACK_FRACTION).max(f64::from_bits(1));
        let min_before = (*before).min(minimum);
        let min_after = (*after).min(minimum);
        let shift = (f64::from(delta) * total).clamp(min_before - *before, *after - min_after);
        *before = (*before + shift).max(min_before);
        *after = (*after - shift).max(min_after);

        Ok(())
    }

    /// 找到面积最大的窗格，建议沿像素尺寸较长的方向切分。
    ///
    /// 面积相同时选排在前面的窗格。容器宽高必须是正的有限数。
    pub fn largest(&self, width: f32, height: f32) -> Option<(PaneId, Side)> {
        if ![width, height]
            .into_iter()
            .all(|size| size.is_finite() && size > 0.0)
        {
            return None;
        }

        let mut largest = None;
        let mut largest_area = -1.0;

        for pane in &self.panes {
            let (_, pane_width) = track_fraction(&self.columns, pane.area.range(Axis::Horizontal));
            let (_, pane_height) = track_fraction(&self.rows, pane.area.range(Axis::Vertical));
            let pane_width = pane_width * f64::from(width);
            let pane_height = pane_height * f64::from(height);
            let area = pane_width * pane_height;

            if area > largest_area {
                let side = if pane_width >= pane_height {
                    Side::Right
                } else {
                    Side::Down
                };
                largest = Some((pane.id, side));
                largest_area = area;
            }
        }

        largest
    }

    fn pane_index(&self, id: PaneId) -> Result<usize, LayoutError> {
        self.panes
            .iter()
            .position(|pane| pane.id == id)
            .ok_or(LayoutError::UnknownPane)
    }

    fn pane(&self, id: PaneId) -> Result<&Pane, LayoutError> {
        self.panes
            .iter()
            .find(|pane| pane.id == id)
            .ok_or(LayoutError::UnknownPane)
    }

    fn tracks_mut(&mut self, axis: Axis) -> &mut Vec<f64> {
        match axis {
            Axis::Horizontal => &mut self.columns,
            Axis::Vertical => &mut self.rows,
        }
    }

    fn split_line(&mut self, axis: Axis, range: Range<usize>) -> Result<usize, LayoutError> {
        let tracks = self.tracks_mut(axis);
        let total: f64 = tracks[range.clone()].iter().sum();
        let midpoint = total * 0.5;
        let tolerance = total * SPLIT_SNAP_FRACTION;
        let mut offset = 0.0;

        for index in range.clone() {
            let track = tracks[index];
            let end = offset + track;
            if end < midpoint - tolerance {
                offset = end;
                continue;
            }

            let line = index + 1;

            // 复用接近中点的分隔线，避免生成两条挨得很近的线。
            if line < range.end && (end - midpoint).abs() <= tolerance {
                return Ok(line);
            }

            let before = midpoint - offset;
            let after = track - before;
            if tracks.len() == MAX_TRACKS || before <= 0.0 || after <= 0.0 {
                return Err(LayoutError::Invalid);
            }

            tracks[index] = before;
            tracks.insert(line, after);

            for pane in &mut self.panes {
                let mut range = pane.area.range(axis);
                range.start += usize::from(range.start >= line);
                range.end += usize::from(range.end >= line);
                pane.area.set_range(axis, range);
            }

            return Ok(line);
        }

        Err(LayoutError::Invalid)
    }
}

fn area(column: u16, row: u16, column_span: u16, row_span: u16) -> Area {
    Area {
        column,
        row,
        column_span,
        row_span,
    }
}

fn even_areas(columns: u16, rows: u16) -> Vec<Area> {
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| area(column, row, 1, 1)))
        .collect()
}

fn one_large_areas(size: u16) -> Vec<Area> {
    let edge = size - 1;
    let mut areas = vec![area(0, 0, edge, edge)];
    areas.extend((0..edge).map(|row| area(edge, row, 1, 1)));
    areas.extend((0..size).map(|column| area(column, edge, 1, 1)));

    areas
}

fn track_fraction(tracks: &[f64], range: Range<usize>) -> (f64, f64) {
    let total: f64 = tracks.iter().sum();
    let offset: f64 = tracks[..range.start].iter().sum();
    let span: f64 = tracks[range].iter().sum();

    (offset / total, span / total)
}
