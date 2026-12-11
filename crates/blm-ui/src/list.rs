use rune::{El, IntoMemoKey, el, row, text};

use crate::button::{GlassHover, pressable};
use crate::theme;

/// 列表项的最小高度
const ITEM_HEIGHT: f32 = 36.0;

/// 列表项按下时缩小的比例, 比按钮轻一些, 因为列表项更宽
const ITEM_PRESS_SCALE: f32 = 0.98;

/// 设置项一行的高度
const SETTING_HEIGHT: f32 = 36.0;

/// 设置项名字占的宽度, 让各行的滑条对齐
const SETTING_LABEL_WIDTH: f32 = 36.0;

/// 设置项数值占的宽度
const SETTING_VALUE_WIDTH: f32 = 28.0;

/// 列表或菜单里可点的一行, 内容从左排起, 由调用方添加
///
/// 用 [`El::on_press`] 设置操作, 选中时用 [`crate::selected`] 标出
pub fn list_item(key: impl IntoMemoKey, label: &str) -> El {
    pressable(row(), key, label)
        .justify_start()
        .w_full()
        .min_h(ITEM_HEIGHT)
        .px(10.0)
        .py(4.0)
        .gap(10.0)
        .press_scale(ITEM_PRESS_SCALE)
        .glass_hover()
}

/// 一行设置: 左边名字, 中间滑条, 右边数值
#[must_use]
pub fn setting_slider(label: &str, value: impl Into<String>, slider: El) -> El {
    row()
        .h(SETTING_HEIGHT)
        .items_center()
        .gap(12.0)
        .child(
            text(label)
                .font(theme::TEXT)
                .color(theme::MUTED)
                .w(SETTING_LABEL_WIDTH),
        )
        .child(slider)
        .child(
            text(value.into())
                .font(theme::TEXT_SMALL)
                .color(theme::FOREGROUND)
                .w(SETTING_VALUE_WIDTH),
        )
}

/// 分隔线
#[must_use]
pub fn separator() -> El {
    el().w_full()
        .py(4.0)
        .child(el().w_full().h(1.0).fill(theme::HOVER_FILL))
}
