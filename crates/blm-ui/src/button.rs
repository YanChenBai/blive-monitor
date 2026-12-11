use rune::{Color, Cursor, El, Icon, IntoMemoKey, icon, row, text};

use crate::glass::raised;
use crate::theme;

/// 文字按钮的高度
const HEIGHT: f32 = 34.0;

/// 不可用时的不透明度
const DISABLED_OPACITY: f32 = 0.4;

/// 按下时缩小到的比例, 像按下一个实体按键
const PRESS_SCALE: f32 = 0.96;

/// 图标按钮小, 按下时缩得多一点才看得出来
const ICON_PRESS_SCALE: f32 = 0.88;

/// 悬停时变亮的倍数, 半透明的按钮底色很淡, 太小看不出来
const HOVER_BRIGHTNESS: f32 = 1.3;

/// 按下时变暗的倍数
const PRESS_BRIGHTNESS: f32 = 0.9;

/// 文字按钮的样式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// 主要操作, 珍珠白的凸起按钮
    ///
    /// 一个界面里最多一个
    Primary,

    /// 普通操作, 半透明的凸起按钮
    Secondary,

    /// 不能撤销的操作, 红色文字
    Danger,
}

/// 胶囊形的文字按钮, 用 [`El::on_press`] 设置操作
///
/// 贴着容器边缘的整宽按钮用 [`block_button`], 和容器的角同心
pub fn button(key: impl IntoMemoKey, label: &str, kind: ButtonKind) -> El {
    let (top, bottom, color) = match kind {
        ButtonKind::Primary => (Color::WHITE, theme::rgb(0xcfcfd6), theme::INVERSE),
        ButtonKind::Secondary => (
            Color::WHITE.alpha(0.16),
            Color::WHITE.alpha(0.05),
            theme::FOREGROUND,
        ),
        ButtonKind::Danger => (
            Color::WHITE.alpha(0.16),
            Color::WHITE.alpha(0.05),
            theme::DANGER,
        ),
    };

    raised(pressable(row(), key, label), top, bottom)
        .hover_border(theme::HOVER_RIM.alpha(0.4))
        .h(HEIGHT)
        .px(18.0)
        .radius(HEIGHT / 2.0)
        .child(text(label).font(theme::TEXT_STRONG).color(color).nowrap())
}

/// 占满容器宽度的文字按钮, 圆角和列表项一样, 放在弹层和模态框底部
pub fn block_button(key: impl IntoMemoKey, label: &str, kind: ButtonKind) -> El {
    button(key, label, kind).w_full().radius(theme::RADIUS)
}

/// 圆形的图标按钮, 用 [`El::on_press`] 设置操作
///
/// 平时只有图标, 悬停时露出底色; `label` 显示为悬停提示
pub fn icon_button(key: impl IntoMemoKey, glyph: &'static Icon, label: &str) -> El {
    pressable(row(), key, label)
        .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
        .radius(theme::ICON_BUTTON / 2.0)
        .press_scale(ICON_PRESS_SCALE)
        .glass_hover()
        // 图标按钮多在画面上, 画面亮时淡的玻璃看不出来
        .hover_fill(theme::VIDEO_HIGHLIGHT)
        .hover_border(Color::WHITE.alpha(0.24))
        .help(label)
        .child(icon(glyph, theme::ICON).color(theme::FOREGROUND))
}

/// 标出当前选中的按钮或列表项: 一块凸起的玻璃
#[must_use]
pub fn selected(element: El, is_selected: bool) -> El {
    let element = element.a11y_selected(is_selected);

    if is_selected {
        raised(element, Color::WHITE.alpha(0.16), Color::WHITE.alpha(0.05))
    } else {
        element
    }
}

/// 悬停时浮出一片薄玻璃: 淡淡的底色和一圈亮边
pub(crate) trait GlassHover {
    /// 设置悬停的外观, 平时完全透明
    #[must_use]
    fn glass_hover(self) -> Self;
}

impl GlassHover for El {
    fn glass_hover(self) -> Self {
        self.border(1.0, Color::TRANSPARENT)
            .hover_border(theme::HOVER_RIM)
            .hover_fill(theme::HOVER_FILL)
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

/// 所有可点元素共用的键盘操作, 焦点外框和按下的手感, 内容由调用方添加
///
/// 悬停变亮, 按下缩小并变暗, 松开后弹回; 都在 80 毫秒以内
pub fn pressable(element: El, key: impl IntoMemoKey, label: &str) -> El {
    element
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .center()
        .radius(theme::RADIUS)
        .continuous_corners()
        .cursor(Cursor::Pointer)
        .hover_brightness(HOVER_BRIGHTNESS)
        .press_brightness(PRESS_BRIGHTNESS)
        .press_scale(PRESS_SCALE)
        .press_motion(theme::HOVER, theme::HOVER)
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
