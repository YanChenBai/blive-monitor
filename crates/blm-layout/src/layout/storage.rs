//! 在读取保存的布局时校验网格和标识，避免损坏的数据进入几何运算。

use serde::Deserialize;

use super::{Axis, Layout, LayoutError, MAX_PANES, MAX_TRACKS, Pane};

#[derive(Deserialize)]
pub(super) struct StoredLayout {
    columns: Vec<f64>,
    rows: Vec<f64>,
    panes: Vec<Pane>,
    next_id: u64,
}

impl TryFrom<StoredLayout> for Layout {
    type Error = LayoutError;

    fn try_from(stored: StoredLayout) -> Result<Self, Self::Error> {
        if !valid_tracks(&stored.columns) || !valid_tracks(&stored.rows) || !valid_panes(&stored) {
            return Err(LayoutError::Invalid);
        }

        Ok(Self {
            columns: stored.columns,
            rows: stored.rows,
            panes: stored.panes,
            next_id: stored.next_id,
        })
    }
}

fn valid_tracks(tracks: &[f64]) -> bool {
    (1..=MAX_TRACKS).contains(&tracks.len())
        && tracks
            .iter()
            .all(|&weight| weight.is_finite() && weight > 0.0)
        && tracks.iter().sum::<f64>().is_finite()
}

fn valid_panes(layout: &StoredLayout) -> bool {
    if !(1..=MAX_PANES).contains(&layout.panes.len()) || layout.next_id > u64::from(u32::MAX) + 1 {
        return false;
    }

    let columns = layout.columns.len();
    let rows = layout.rows.len();
    let mut covered = 0u64;

    for (index, pane) in layout.panes.iter().enumerate() {
        let horizontal = pane.area.range(Axis::Horizontal);
        let vertical = pane.area.range(Axis::Vertical);
        if horizontal.is_empty()
            || vertical.is_empty()
            || horizontal.end > columns
            || vertical.end > rows
            || u64::from(pane.id.0) >= layout.next_id
        {
            return false;
        }

        for other in &layout.panes[..index] {
            let other_horizontal = other.area.range(Axis::Horizontal);
            let other_vertical = other.area.range(Axis::Vertical);
            let overlaps = horizontal.start < other_horizontal.end
                && other_horizontal.start < horizontal.end
                && vertical.start < other_vertical.end
                && other_vertical.start < vertical.end;

            if other.id == pane.id || overlaps {
                return false;
            }
        }

        covered += horizontal.len() as u64 * vertical.len() as u64;
    }

    // 已知矩形不越界且互不重叠，只要总格数相等就没有空洞，无需分配整张网格。
    covered == columns as u64 * rows as u64
}
