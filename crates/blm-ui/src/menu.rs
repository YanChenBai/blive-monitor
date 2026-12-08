//! 菜单里的各种行，放进 [`popover`](crate::popover) 使用。

use rune::{El, Icon, Side, col, el, icon, row, spacer, text};

use crate::{button, icon_button, icons, theme};

const MIN_WIDTH: f32 = 176.0;

/// 菜单的容器，方向键在各行之间移动。
pub fn menu_panel(label: &str, items: impl IntoIterator<Item = El>) -> El {
    col()
        .role("menu")
        .label(label)
        .min_w(MIN_WIDTH)
        .focus_group()
        .children(items)
}

/// 一行操作，用 [`El::on_press`] 设置。
pub fn menu_item(key: impl Into<String>, glyph: &'static Icon, label: &str) -> El {
    button::pressable(row(), key, label)
        .role("menuitem")
        .justify_start()
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .hover_fill(theme::HIGHLIGHT)
        .child(icon(glyph, theme::ICON).color(theme::MUTED))
        .child(
            text(label)
                .font(theme::TEXT)
                .color(theme::FOREGROUND)
                .nowrap(),
        )
}

/// 分隔线。
pub fn menu_separator() -> El {
    el().w_full()
        .py(4.0)
        .child(el().w_full().h(1.0).fill(theme::BORDER))
}

/// 一行四个方向的箭头，依次是左、上、下、右，和键盘的方向键一致。
///
/// `is_enabled` 返回 `false` 的方向不能点。
pub fn menu_directions<S: 'static>(
    key: &str,
    label: &str,
    is_enabled: impl Fn(Side) -> bool,
    on_press: impl Fn(&mut S, Side) + Clone + 'static,
) -> El {
    let directions = [
        (Side::Left, &icons::ARROW_LEFT, "左"),
        (Side::Top, &icons::ARROW_UP, "上"),
        (Side::Bottom, &icons::ARROW_DOWN, "下"),
        (Side::Right, &icons::ARROW_RIGHT, "右"),
    ];
    let arrows = directions.map(|(side, glyph, name)| {
        let on_press = on_press.clone();
        let arrow = icon_button(format!("{key}/{name}"), glyph, &format!("{label}：{name}"))
            .role("menuitem")
            .on_press(move |state: &mut S| on_press(state, side));

        button::disabled(arrow, !is_enabled(side))
    });

    row()
        .key(key)
        .w_full()
        .center_y()
        .gap(2.0)
        .pl(8.0)
        .py(2.0)
        .child(
            text(label)
                .font(theme::TEXT)
                .color(theme::FOREGROUND)
                .nowrap(),
        )
        .child(spacer())
        .child(el().w(16.0))
        .children(arrows)
}
