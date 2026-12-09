use blm_layout::{Layout, MAX_PANES, PaneId, Rect, Side};
use blm_ui::theme;
use rune::{Anim, Drag, El, Phase, Transition, Tx, col, row, text};

use super::MainWindow;
use crate::panes::Zone;

/// 移动超过这么远才算拖动, 否则是点击
const THRESHOLD: f32 = 6.0;

/// 离边缘不超过窗格这么大的比例时, 切出新窗格
const EDGE_FRACTION: f32 = 0.25;

/// 压暗目标区域
///
/// 用浅色会在白底画面上看不见
const HIGHLIGHT_OPACITY: f32 = 0.5;

/// 预览和目标边缘之间的距离
const HIGHLIGHT_INSET: f32 = 8.0;

/// 预览边框的不透明度
const BORDER_OPACITY: f32 = 0.6;

/// 预览文字背景的不透明度
const LABEL_OPACITY: f32 = 0.85;

/// 鼠标和跟着它的头像之间的距离
const POINTER_GAP: f32 = 12.0;

/// 跟着鼠标的头像的大小
const AVATAR: f32 = 24.0;

/// 正在拖动, 松手后会发生的改变
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Gesture {
    /// 移动窗格的内容
    ///
    /// 不在任何可以放下的位置时, 目标为空
    Move {
        /// 正在拖动的窗格
        source: PaneId,

        /// 松手后放到哪个窗格的哪个位置
        target: Option<(PaneId, Zone)>,

        /// 鼠标位置, 占窗口宽高的比例
        point: (f32, f32),
    },

    /// 拖动分隔线越过空窗格, 松手后向这一侧扩大
    Merge {
        /// 要扩大的窗格
        pane: PaneId,

        /// 向哪一侧扩大
        side: Side,
    },
}

/// 处理在窗格画面上的拖动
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
            // 拖动中默认不做动画, 这里让预览在各个位置之间平滑移动
            tx.animated();
            window.flyout.close();
            window.gesture = Some(Gesture::Move {
                source,
                target: target(window, source, point),
                point,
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

/// 鼠标下面可以放下的位置, `point` 是占窗口宽高的比例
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

/// 鼠标下面的窗格和它的位置
fn pane_at(layout: &Layout, (x, y): (f32, f32)) -> Option<(PaneId, Rect)> {
    layout.panes().iter().find_map(|pane| {
        let rect = layout.rect(pane.id())?;
        let is_inside = (rect.x..rect.x + rect.width).contains(&x)
            && (rect.y..rect.y + rect.height).contains(&y);

        is_inside.then_some((pane.id(), rect))
    })
}

/// 角落同时靠近两条边, 选更近的一条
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

/// 标出松手后会占用的位置
pub(super) fn view(window: &MainWindow, size: (f32, f32)) -> Option<El> {
    let layout = window.panes.layout();
    let (rect, label) = match window.gesture? {
        Gesture::Move { target, .. } => {
            let (pane, zone) = target?;
            let rect = layout.rect(pane)?;
            match zone {
                Zone::Center if window.panes.get(pane).is_none() => (rect, "移到这里"),
                Zone::Center => (rect, "交换"),
                Zone::Edge(side) => (half(rect, side), "放到这一侧"),
            }
        }
        Gesture::Merge { pane, side } => {
            let mut merged = layout.clone();
            merged
                .grow(pane, side, |pane| window.panes.get(pane).is_none())
                .ok()?;
            (merged.rect(pane)?, "合并")
        }
    };

    Some(highlight_view(rect, label, size))
}

/// 压暗的目标区域和中间的说明
fn highlight_view(rect: Rect, label: &str, size: (f32, f32)) -> El {
    let label = row()
        .px(12.0)
        .py(6.0)
        .radius(theme::RADIUS_POPOVER)
        .fill(theme::BACKGROUND.alpha(LABEL_OPACITY))
        .child(
            text(label)
                .font(theme::TEXT)
                .color(theme::FOREGROUND)
                .nowrap(),
        );

    // 内缩一点, 看起来是放进窗格里, 而不是盖住它
    col()
        .key("drop-highlight")
        .absolute(
            rect.x * size.0 + HIGHLIGHT_INSET,
            rect.y * size.1 + HIGHLIGHT_INSET,
        )
        .size(
            rect.width * size.0 - HIGHLIGHT_INSET * 2.0,
            rect.height * size.1 - HIGHLIGHT_INSET * 2.0,
        )
        .center()
        .radius(theme::RADIUS_MODAL)
        .fill(theme::BACKGROUND.alpha(HIGHLIGHT_OPACITY))
        .border(1.0, theme::FOREGROUND.alpha(BORDER_OPACITY))
        .frame_motion(theme::ENTER)
        .transition(Transition::opacity())
        .transition_motion(theme::ENTER, theme::EXIT)
        .child(label)
}

/// 跟着鼠标的主播头像和名字
pub(super) fn dragged_view(window: &MainWindow) -> Option<El> {
    let Some(Gesture::Move { source, point, .. }) = window.gesture else {
        return None;
    };
    let room = window.panes.get(source)?.room.as_ref()?;
    let (x, y) = (point.0 * window.size.0, point.1 * window.size.1);
    let top = Some(y + POINTER_GAP);
    // 右半边放到鼠标左侧, 避免超出窗口
    let element = if point.0 > 0.5 {
        row().pin(None, top, Some(window.size.0 - x + POINTER_GAP), None)
    } else {
        row().pin(Some(x + POINTER_GAP), top, None, None)
    };

    Some(
        element
            .key("dragged")
            .frame_motion(Anim::INSTANT)
            .center_y()
            .gap(8.0)
            .pl(6.0)
            .pr(12.0)
            .py(6.0)
            .radius(theme::RADIUS_POPOVER)
            .fill(theme::CARD)
            .border(1.0, theme::BORDER)
            .shadow(8.0, 24.0, theme::SHADOW)
            .child(window.avatar(room, AVATAR))
            .child(
                text(room.name.as_str())
                    .font(theme::TEXT_STRONG)
                    .color(theme::FOREGROUND)
                    .nowrap(),
            ),
    )
}

/// 矩形靠某一侧的一半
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

    /// 占窗口右上角四分之一的窗格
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

    /// 同时靠近两条边时, 选更近的一条
    #[test]
    fn corner_uses_the_nearer_edge() {
        assert_eq!(zone_at(RECT, (0.51, 0.1)), Zone::Edge(Side::Left));
    }
}
