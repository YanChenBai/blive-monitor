use rune::{Color, El, row, text};

use crate::theme;

/// 标签的高度
const HEIGHT: f32 = 20.0;

/// 标签底色的不透明度, 透出后面的颜色
const FILL_OPACITY: f32 = 0.16;

/// 小标签, 例如"默认", "需要重新登录"
///
/// 文字用 `color`, 底色是同一种颜色的浅色
#[must_use]
pub fn badge(label: &str, color: Color) -> El {
    row()
        .h(HEIGHT)
        .px(8.0)
        .center()
        .radius(HEIGHT / 2.0)
        .fill(color.alpha(FILL_OPACITY))
        .child(text(label).font(theme::TEXT_SMALL).color(color).nowrap())
}
