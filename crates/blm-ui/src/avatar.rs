use rune::{Color, El, Pixels, SurfaceFit, TextStyle, el, text};

use crate::theme;

/// 首字大小占头像边长的比例
const INITIAL_RATIO: f32 = 0.45;

/// 圆形头像, 图片还没有加载时显示名字的第一个字
///
/// `size` 是边长
#[must_use]
pub fn avatar(name: &str, image: Option<&Pixels>, size: f32) -> El {
    let frame = el()
        .size(size, size)
        .center()
        .fill(theme::HIGHLIGHT)
        .clip_rounded(size / 2.0)
        .radius(size / 2.0)
        // 一圈淡淡的亮边, 头像在深色画面上也有轮廓
        .border(1.5, Color::WHITE.alpha(0.22))
        .shadow(2.0, 6.0, Color::BLACK.alpha(0.4))
        .a11y_hidden();

    if let Some(image) = image {
        return frame.pixels_fit(image, SurfaceFit::Fill);
    }

    let initial = name
        .chars()
        .next()
        .map_or("", |character| &name[..character.len_utf8()]);
    let style = TextStyle::new(size * INITIAL_RATIO, 600.0);

    frame.child(text(initial).font(style).color(theme::FOREGROUND))
}
