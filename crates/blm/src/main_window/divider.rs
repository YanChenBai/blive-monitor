use blm_layout::{Axis, PaneId, Rect, Side};
use blm_ui::theme;
use rune::{Cursor, Drag, El, Phase, Tx, el};

use super::MainWindow;
use super::rearrange::Gesture;

/// 可以按住的宽度, 比看得见的缝宽
const THICKNESS: f32 = 8.0;

/// 悬停和拖动时显示的细线
const LINE: f32 = 2.0;

/// 细线的不透明度
const LINE_OPACITY: f32 = 0.7;

/// 分隔线停住以后, 鼠标再往前这么多 (占窗口的比例) 就合并
const MERGE_OVERSHOOT: f32 = 0.04;

/// 窗格右边或下边的一段分隔线
///
/// 共用一条线的各段一起移动
#[derive(Clone, Copy)]
struct Divider {
    /// 分隔线左边或上边的窗格
    pane: PaneId,

    /// 横轴调整列宽, 纵轴调整行高
    axis: Axis,
}

/// 所有窗格之间的分隔线, 独占时没有
pub(super) fn view(window: &MainWindow, size: (f32, f32)) -> Vec<El> {
    if window.panes.solo().is_some() {
        return Vec::new();
    }

    let layout = window.panes.layout();

    layout
        .panes()
        .iter()
        .filter_map(|pane| Some((pane.id(), layout.rect(pane.id())?)))
        .flat_map(|(pane, rect)| {
            [Axis::Horizontal, Axis::Vertical]
                .into_iter()
                // 贴着窗口边缘的一侧没有分隔线
                .filter(move |axis| end(rect, *axis) < 0.999)
                .map(move |axis| divider_view(Divider { pane, axis }, rect, size))
        })
        .collect()
}

/// 一段可以拖动的分隔线, 悬停时显示细线
fn divider_view(divider: Divider, rect: Rect, size: (f32, f32)) -> El {
    let (x, y) = (rect.x * size.0, rect.y * size.1);
    let (width, height) = (rect.width * size.0, rect.height * size.1);
    let half = THICKNESS / 2.0;
    let offset = (THICKNESS - LINE) / 2.0;
    let line = match divider.axis {
        Axis::Horizontal => el().absolute(offset, 0.0).size(LINE, height),
        Axis::Vertical => el().absolute(0.0, offset).size(width, LINE),
    };
    let element = match divider.axis {
        Axis::Horizontal => el()
            .absolute(x + width - half, y)
            .size(THICKNESS, height)
            .cursor(Cursor::ResizeEw),
        Axis::Vertical => el()
            .absolute(x, y + height - half)
            .size(width, THICKNESS)
            .cursor(Cursor::ResizeNs),
    };

    element
        .key(format!("divider/{:?}/{:?}", divider.pane, divider.axis))
        .hover_group()
        .on_drag(move |window: &mut MainWindow, drag, tx| {
            handle_drag(window, divider, drag, tx);
        })
        .child(
            line.fill(theme::FOREGROUND.alpha(LINE_OPACITY))
                .group_opacity(0.0, 1.0)
                .hover_motion(theme::HOVER, theme::HOVER),
        )
}

/// 跟随鼠标移动分隔线, 松手时按需要合并空窗格
fn handle_drag(window: &mut MainWindow, divider: Divider, drag: &mut Drag, tx: &mut Tx) {
    let Some(position) = position(window, divider) else {
        return;
    };

    match drag.phase {
        Phase::Down => {
            window.flyout.close();
            drag.data = position;
        }
        Phase::Move => {
            let travel = match divider.axis {
                Axis::Horizontal => drag.dx / window.size.0,
                Axis::Vertical => drag.dy / window.size.1,
            };
            move_to(window, divider, drag.data + travel);

            let [x, y] = drag.window_point();
            let point = (x / window.size.0, y / window.size.1);
            window.gesture = merge(window, divider, drag.data + travel, point);
            // 合并时其他行保持原来的大小, 所以先把线放回去
            if window.gesture.is_some() {
                move_to(window, divider, drag.data);
            }
        }
        Phase::Up => {
            let gesture = window.gesture.take();
            if drag.cancelled() {
                move_to(window, divider, drag.data);
                return;
            }

            if let Some(Gesture::Merge { pane, side }) = gesture {
                tx.animated();
                if let Err(error) = window.panes.grow(pane, side) {
                    tracing::warn!("合并窗格失败：{error}");
                }
            }
        }
    }
}

/// 分隔线现在的位置, 占窗口宽或高的比例
fn position(window: &MainWindow, divider: Divider) -> Option<f32> {
    let rect = window.panes.layout().rect(divider.pane)?;

    Some(end(rect, divider.axis))
}

/// 矩形在这个轴上的结束位置
fn end(rect: Rect, axis: Axis) -> f32 {
    match axis {
        Axis::Horizontal => rect.x + rect.width,
        Axis::Vertical => rect.y + rect.height,
    }
}

/// 把分隔线移到指定位置, 放不下时停在最近的位置
fn move_to(window: &mut MainWindow, divider: Divider, target: f32) {
    let Some(position) = position(window, divider) else {
        return;
    };

    let result = window
        .panes
        .move_divider(divider.pane, divider.axis, target - position);
    if let Err(error) = result {
        tracing::warn!("移动分隔线失败：{error}");
    }
}

/// 鼠标越过分隔线能到的最远位置, 并且那一侧是空窗格时, 返回要做的合并
fn merge(window: &MainWindow, divider: Divider, target: f32, point: (f32, f32)) -> Option<Gesture> {
    let overshoot = target - position(window, divider)?;
    if overshoot.abs() < MERGE_OVERSHOOT {
        return None;
    }

    let (pane, side) = match (divider.axis, overshoot > 0.0) {
        (Axis::Horizontal, true) => (divider.pane, Side::Right),
        (Axis::Vertical, true) => (divider.pane, Side::Down),
        (Axis::Horizontal, false) => (neighbor(window, divider, point)?, Side::Left),
        (Axis::Vertical, false) => (neighbor(window, divider, point)?, Side::Up),
    };

    window
        .panes
        .can_grow(pane, side)
        .then_some(Gesture::Merge { pane, side })
}

/// 分隔线另一侧, 和鼠标在同一行或同一列的窗格
fn neighbor(window: &MainWindow, divider: Divider, (x, y): (f32, f32)) -> Option<PaneId> {
    let layout = window.panes.layout();
    let area = layout
        .panes()
        .iter()
        .find(|pane| pane.id() == divider.pane)?
        .area();

    layout
        .panes()
        .iter()
        .find(|pane| {
            let Some(rect) = layout.rect(pane.id()) else {
                return false;
            };
            match divider.axis {
                Axis::Horizontal => {
                    pane.area().column == area.column + area.column_span
                        && (rect.y..rect.y + rect.height).contains(&y)
                }
                Axis::Vertical => {
                    pane.area().row == area.row + area.row_span
                        && (rect.x..rect.x + rect.width).contains(&x)
                }
            }
        })
        .map(blm_layout::Pane::id)
}
