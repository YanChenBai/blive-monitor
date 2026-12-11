use rune::{Align, El, IntoMemoKey, Side, Transition, Vec2, col};

use crate::glass::{Glass, glass};
use crate::theme;

/// 弹层和锚点之间的距离
const GAP: f32 = 12.0;

/// 右键菜单和鼠标之间的距离, 比 [`GAP`] 小, 菜单紧挨着鼠标
const CONTEXT_GAP: f32 = 4.0;

/// 弹层刚出现时的大小比例
const POP_SCALE: f32 = 0.9;

/// 在 `anchor` 旁边显示弹层, 放不下时换到另一侧
///
/// 从靠近锚点的地方长出来; 点外面或按 Esc 时调用 `close`
///
/// 返回值要挂在窗口的最外层, 否则会被上层元素裁掉
pub fn popover<S: 'static>(
    key: impl IntoMemoKey,
    anchor: impl Into<String>,
    side: Side,
    align: Align,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> El {
    floating(
        key,
        anchor,
        side,
        align,
        surface(content, side, align),
        close,
    )
}

/// 在鼠标位置 `anchor` 打开的菜单: 出现在鼠标右下方, 和系统的右键菜单一样
///
/// 下面放不下时往上挪, 右边放不下时换到左边, 菜单总是完整的.
/// [`popover`] 放在鼠标下方时, 上下都放不下会把底板缩短, 菜单项就露到底板外面;
/// Rune 只在侧边的垂直方向上把弹层挪进窗口, 所以放在鼠标右侧
pub fn context_popover<S: 'static>(
    key: impl IntoMemoKey,
    anchor: impl Into<String>,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> El {
    pop(
        surface(content, Side::Right, Align::Start),
        Side::Right,
        Align::Start,
    )
    .key(key)
    .anchored(anchor, Side::Right, Align::Start, CONTEXT_GAP)
    .modal(true, close)
}

/// 和 [`popover`] 一样出现在 `anchor` 旁边, 但不加弹层的底板
///
/// 用于本身已经有外观的内容, 例如一条胶囊, 套上底板会多出一层
pub fn floating<S: 'static>(
    key: impl IntoMemoKey,
    anchor: impl Into<String>,
    side: Side,
    align: Align,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> El {
    pop(content, side, align)
        .key(key)
        .anchored_fit(anchor, side, align, GAP)
        .modal(true, close)
}

/// 弹层的外观和出现动画, 用于悬停显示等不需要拦住外面操作的弹层
///
/// `side` 和 `align` 是弹层在锚点的哪一侧, 怎么对齐, 弹层从靠近锚点的地方长出来
#[must_use]
pub fn surface(content: El, side: Side, align: Align) -> El {
    let panel = col()
        .radius(theme::RADIUS_POPOVER)
        .padding(theme::POPOVER_PADDING)
        .child(content);

    glass(pop(panel, side, align), Glass::Regular)
}

/// 从靠近锚点的地方长出来的出现动画
fn pop(element: El, side: Side, align: Align) -> El {
    element
        .transition(Transition::scale_anchor(POP_SCALE, grow_from(side, align)))
        .transition_motion(theme::POP, theme::EXIT)
}

/// 弹层缩放的中心, 在靠近锚点的边上, 用弹层自身的比例表示
fn grow_from(side: Side, align: Align) -> Vec2 {
    let along = match align {
        Align::Start => 0.0,
        Align::End => 1.0,
        _ => 0.5,
    };

    match side {
        Side::Top => Vec2::new(along, 1.0),
        Side::Bottom => Vec2::new(along, 0.0),
        Side::Left => Vec2::new(1.0, along),
        Side::Right => Vec2::new(0.0, along),
    }
}

#[cfg(test)]
mod tests;
