use rune::{Align, El, Side, Transition, col};

use crate::theme;

/// 弹层和锚点之间的距离
const GAP: f32 = 6.0;

/// 在 `anchor` 旁边显示弹层, 放不下时换到另一侧
///
/// 点外面或按 Esc 时调用 `close`
///
/// 返回值要挂在窗口的最外层, 否则会被上层元素裁掉
pub fn popover<S: 'static>(
    key: impl Into<String>,
    anchor: impl Into<String>,
    side: Side,
    align: Align,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> El {
    surface(content)
        .key(key)
        .anchored_fit(anchor, side, align, GAP)
        .modal(true, close)
}

/// 弹层的外观和出现动画, 用于悬停显示等不需要拦住外面操作的弹层
#[must_use]
pub fn surface(content: El) -> El {
    col()
        .fill(theme::BACKGROUND)
        .border(1.0, theme::BORDER)
        .radius(theme::RADIUS_POPOVER)
        .shadow(8.0, 24.0, theme::SHADOW)
        .padding(4.0)
        .transition(Transition::opacity())
        .transition_motion(theme::ENTER, theme::EXIT)
        .child(content)
}

#[cfg(test)]
mod tests;
