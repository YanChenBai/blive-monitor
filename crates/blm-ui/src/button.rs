use rune::{Cursor, El, Icon, icon, row, text};

use crate::theme;

/// 文字按钮的高度
const HEIGHT: f32 = 32.0;

/// 不可用时的不透明度
const DISABLED_OPACITY: f32 = 0.4;

/// 文字按钮的样式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// 主要操作, 浅色底
    ///
    /// 一个界面里最多一个
    Primary,

    /// 普通操作, 深色底
    Secondary,

    /// 不能撤销的操作, 红色文字
    Danger,
}

/// 文字按钮, 用 [`El::on_press`] 设置操作
pub fn button(key: impl Into<String>, label: &str, kind: ButtonKind) -> El {
    let (fill, hover, color) = match kind {
        ButtonKind::Primary => (theme::FOREGROUND, theme::FOCUS, theme::INVERSE),
        ButtonKind::Secondary => (theme::HIGHLIGHT, theme::FAINT, theme::FOREGROUND),
        ButtonKind::Danger => (theme::HIGHLIGHT, theme::FAINT, theme::DANGER),
    };

    pressable(row(), key, label)
        .h(HEIGHT)
        .px(14.0)
        .fill(fill)
        .hover_fill(hover)
        .child(text(label).font(theme::TEXT).color(color).nowrap())
}

/// 只有图标的按钮, 用 [`El::on_press`] 设置操作
///
/// `label` 显示为悬停提示
pub fn icon_button(key: impl Into<String>, glyph: &'static Icon, label: &str) -> El {
    pressable(row(), key, label)
        .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
        .hover_fill(theme::VIDEO_HIGHLIGHT)
        .help(label)
        .child(icon(glyph, theme::ICON).color(theme::FOREGROUND))
}

/// 标出当前选中的按钮或列表项
#[must_use]
pub fn selected(element: El, is_selected: bool) -> El {
    let element = element.a11y_selected(is_selected);

    if is_selected {
        element.fill(theme::HIGHLIGHT)
    } else {
        element
    }
}

/// 让按钮变暗且不能操作
///
/// 要在设置 [`El::on_press`] 之后调用
#[must_use]
pub fn disabled(element: El, is_disabled: bool) -> El {
    if !is_disabled {
        return element;
    }

    // 去掉悬停和按下的反馈, 并拦住点击
    element
        .disabled(true)
        .inert()
        .opacity(DISABLED_OPACITY)
        .cursor(Cursor::Default)
}

/// 所有可点元素共用的键盘操作, 焦点外框和动画, 内容由调用方添加
pub fn pressable(element: El, key: impl Into<String>, label: &str) -> El {
    element
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .center()
        .radius(theme::RADIUS)
        .cursor(Cursor::Pointer)
        .hover_motion(theme::HOVER, theme::HOVER)
        .focus_ring(2.0, 1.0, theme::FOCUS)
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime};

    use super::*;

    /// 记录按钮被按了几次
    struct State {
        is_disabled: bool,
        presses: usize,
    }

    /// 只有一个按钮的界面
    fn runtime(is_disabled: bool) -> Runtime<State> {
        let view = |state: &State, _: &mut Cx<State>| {
            let button = button("button", "按钮", ButtonKind::Primary)
                .on_press(|state: &mut State| state.presses += 1);

            row().child(disabled(button, state.is_disabled))
        };
        let state = State {
            is_disabled,
            presses: 0,
        };
        let mut runtime = Runtime::new(state, view, (200.0, 100.0), Env::new(true, 1.0));
        runtime.frame(0.0);

        runtime
    }

    /// 点击一次, 再用 Tab 获得焦点并各按一次回车和空格
    fn click_and_press_keys(runtime: &mut Runtime<State>) {
        runtime.pointer_down(10.0, 10.0);
        runtime.pointer_up(10.0, 10.0);
        runtime.frame(0.0);

        for key in [Key::Tab, Key::Enter, Key::Text(" ".into())] {
            runtime.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            runtime.frame(0.0);
        }
    }

    #[test]
    fn button_responds_to_click_enter_and_space() {
        let mut runtime = runtime(false);
        click_and_press_keys(&mut runtime);
        assert_eq!(runtime.state.presses, 3);
    }

    #[test]
    fn disabled_button_ignores_click_and_keys() {
        let mut runtime = runtime(true);
        click_and_press_keys(&mut runtime);
        assert_eq!(runtime.state.presses, 0);
    }
}
