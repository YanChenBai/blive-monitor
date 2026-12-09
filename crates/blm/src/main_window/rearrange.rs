//! 拖动窗格：放到中间交换，放到边缘切出新窗格。

use blm_layout::{Layout, MAX_PANES, PaneId, Rect, Side};
use blm_ui::theme;
use rune::{Drag, El, Phase, Tx, col, text};

use super::MainWindow;
use crate::panes::Zone;

/// 移动超过这么远才算拖动，否则是点击。
const THRESHOLD: f32 = 6.0;

/// 离边缘不超过窗格这么大的比例时，切出新窗格。
const EDGE_FRACTION: f32 = 0.25;

const HIGHLIGHT_OPACITY: f32 = 0.25;

/// 正在拖动、松手后会发生的改变。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Gesture {
    /// 移动窗格的内容。不在任何可以放下的位置时，目标为空。
    Move {
        source: PaneId,
        target: Option<(PaneId, Zone)>,
    },

    /// 拖动分隔线越过空窗格，松手后向这一侧扩大。
    Merge { pane: PaneId, side: Side },
}

/// 处理在窗格画面上的拖动。
pub(super) fn handle_drag(window: &mut MainWindow, source: PaneId, drag: &Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {}
        Phase::Move => {
            let is_dragging = matches!(window.gesture, Some(Gesture::Move { .. }));
            if window.panes.solo().is_some() || (!is_dragging && drag.dx.hypot(drag.dy) < THRESHOLD)
            {
                return;
            }

            let [x, y] = drag.window_point();
            let point = (x / window.size.0, y / window.size.1);
            window.flyout.close();
            window.gesture = Some(Gesture::Move {
                source,
                target: target(window, source, point),
            });
        }
        Phase::Up => {
            let gesture = window.gesture.take();
            let Some(Gesture::Move {
                target: Some((target, zone)),
                ..
            }) = gesture
            else {
                return;
            };
            if drag.cancelled() {
                return;
            }

            tx.animated();
            if let Err(error) = window.panes.drop_on(source, target, zone) {
                tracing::warn!("移动窗格失败：{error}");
            }
        }
    }
}

/// 鼠标下面可以放下的位置，`point` 是占窗口宽高的比例。
fn target(window: &MainWindow, source: PaneId, point: (f32, f32)) -> Option<(PaneId, Zone)> {
    let layout = window.panes.layout();
    let (pane, rect) = pane_at(layout, point)?;
    if pane == source {
        return None;
    }

    let is_empty = window.panes.get(pane).is_none();
    let is_full = layout.panes().len() >= MAX_PANES;
    let zone = if is_empty || is_full {
        Zone::Center
    } else {
        zone_at(rect, point)
    };

    Some((pane, zone))
}

fn pane_at(layout: &Layout, (x, y): (f32, f32)) -> Option<(PaneId, Rect)> {
    layout.panes().iter().find_map(|pane| {
        let rect = layout.rect(pane.id())?;
        let is_inside = (rect.x..rect.x + rect.width).contains(&x)
            && (rect.y..rect.y + rect.height).contains(&y);

        is_inside.then_some((pane.id(), rect))
    })
}

/// 角落同时靠近两条边，选更近的一条。
fn zone_at(rect: Rect, (x, y): (f32, f32)) -> Zone {
    let x = (x - rect.x) / rect.width;
    let y = (y - rect.y) / rect.height;
    let edges = [
        (x, Side::Left),
        (1.0 - x, Side::Right),
        (y, Side::Up),
        (1.0 - y, Side::Down),
    ];

    edges
        .into_iter()
        .filter(|(distance, _)| *distance <= EDGE_FRACTION)
        .min_by(|left, right| left.0.total_cmp(&right.0))
        .map_or(Zone::Center, |(_, side)| Zone::Edge(side))
}

/// 标出松手后会占用的位置。
pub(super) fn view(window: &MainWindow, size: (f32, f32)) -> Option<El> {
    let layout = window.panes.layout();
    let (rect, label) = match window.gesture? {
        Gesture::Move { target, .. } => {
            let (pane, zone) = target?;
            let rect = layout.rect(pane)?;
            match zone {
                Zone::Center if window.panes.get(pane).is_none() => (rect, "松手放到这里"),
                Zone::Center => (rect, "松手交换"),
                Zone::Edge(side) => (half(rect, side), "松手切出窗格"),
            }
        }
        Gesture::Merge { pane, side } => {
            let mut merged = layout.clone();
            merged
                .grow(pane, side, |pane| window.panes.get(pane).is_none())
                .ok()?;
            (merged.rect(pane)?, "松手合并")
        }
    };

    Some(
        col()
            .key("drop-highlight")
            .absolute(rect.x * size.0, rect.y * size.1)
            .size(rect.width * size.0, rect.height * size.1)
            .center()
            .fill(theme::FOREGROUND.alpha(HIGHLIGHT_OPACITY))
            .border(2.0, theme::FOREGROUND)
            .child(
                text(label)
                    .font(theme::TEXT_TITLE)
                    .color(theme::FOREGROUND)
                    .text_stroke(1.5, theme::BACKGROUND)
                    .nowrap(),
            ),
    )
}

fn half(rect: Rect, side: Side) -> Rect {
    let (width, height) = (rect.width / 2.0, rect.height / 2.0);

    match side {
        Side::Left => Rect { width, ..rect },
        Side::Right => Rect {
            x: rect.x + width,
            width,
            ..rect
        },
        Side::Up => Rect { height, ..rect },
        Side::Down => Rect {
            y: rect.y + height,
            height,
            ..rect
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect {
        x: 0.5,
        y: 0.0,
        width: 0.5,
        height: 0.5,
    };

    #[test]
    fn middle_of_a_pane_is_the_center() {
        assert_eq!(zone_at(RECT, (0.75, 0.25)), Zone::Center);
    }

    #[test]
    fn each_edge_splits_towards_that_side() {
        let points = [(0.55, 0.25), (0.95, 0.25), (0.75, 0.05), (0.75, 0.45)];
        let zones = points.map(|point| zone_at(RECT, point));
        assert_eq!(
            zones,
            [Side::Left, Side::Right, Side::Up, Side::Down].map(Zone::Edge)
        );
    }

    #[test]
    fn corner_uses_the_nearer_edge() {
        assert_eq!(zone_at(RECT, (0.51, 0.1)), Zone::Edge(Side::Left));
    }
}
