use rune::{El, Side, col, row, text};

use crate::button::{GlassHover, pressable};
use crate::glass::{Glass, glass};
use crate::theme;

/// 胶囊里元素和边缘的距离
const PADDING: f32 = 3.0;

/// 胶囊的高度, 正好放下一排圆形图标按钮
const HEIGHT: f32 = theme::ICON_BUTTON + PADDING * 2.0;

/// 画面上横着的一组控件, 装在一条玻璃胶囊里, 不会和画面混在一起
#[must_use]
pub fn capsule(key: impl Into<String>, children: impl IntoIterator<Item = El>) -> El {
    bar(row().h(HEIGHT), key, children)
}

/// 竖着的胶囊, 例如左侧的功能栏
///
/// 悬停提示出现在右边, 不挡住上下相邻的按钮
#[must_use]
pub fn capsule_column(key: impl Into<String>, children: impl IntoIterator<Item = El>) -> El {
    let children = children
        .into_iter()
        .map(|child| child.help_side(Side::Right));

    bar(col().w(HEIGHT), key, children)
}

/// 胶囊共用的外观
fn bar(element: El, key: impl Into<String>, children: impl IntoIterator<Item = El>) -> El {
    let bar = element
        .key(key)
        .role("toolbar")
        .items_center()
        .gap(2.0)
        .padding(PADDING)
        .radius(HEIGHT / 2.0)
        .children(children);

    glass(bar, Glass::Thin)
}

/// 胶囊里的文字, 例如开播时长
#[must_use]
pub fn capsule_text(content: impl Into<String>) -> El {
    text(content.into())
        .font(theme::TEXT_STRONG)
        .color(theme::FOREGROUND)
        .nowrap()
        .px(8.0)
}

/// 胶囊里的文字按钮, 例如清晰度, 用 [`El::on_press`] 设置操作
pub fn capsule_button(key: impl Into<String>, label: &str) -> El {
    pressable(row(), key, label)
        .h(theme::ICON_BUTTON)
        .px(12.0)
        .radius(theme::ICON_BUTTON / 2.0)
        .glass_hover()
        .child(
            text(label)
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .nowrap(),
        )
}
