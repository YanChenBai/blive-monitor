use rune::{Color, El, Shadow};

use crate::theme;

/// 玻璃的厚度, 越厚底色越不透明, 阴影越深
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glass {
    /// 画面上的胶囊控件, 尽量透出画面
    Thin,

    /// 弹层和菜单
    Regular,

    /// 模态框
    Thick,
}

/// 柔光玻璃: 圆角用平滑的连续曲线, 模糊后面的内容, 叠一层半透明的底色和从上往下变淡的高光, 边缘顶部受光
///
/// 只设置外观, 圆角和内边距由调用方决定
#[must_use]
pub fn glass(element: El, glass: Glass) -> El {
    let (tint, blur, shadow) = match glass {
        Glass::Thin => (0.45, 16.0, (4.0, 14.0, 0.35)),
        Glass::Regular => (0.68, 24.0, (12.0, 36.0, 0.5)),
        Glass::Thick => (0.76, 32.0, (20.0, 60.0, 0.6)),
    };
    let (shadow_y, shadow_blur, shadow_alpha) = shadow;

    element
        .continuous_corners()
        .backdrop_blur(blur)
        .fill(theme::GLASS.alpha(tint))
        .gradient(Color::WHITE.alpha(0.09), Color::WHITE.alpha(0.01))
        .border_gradient(1.0, Color::WHITE.alpha(0.22), Color::WHITE.alpha(0.04))
        .box_shadow(Shadow {
            x: 0.0,
            y: shadow_y,
            blur: shadow_blur,
            spread: 0.0,
            color: Color::BLACK.alpha(shadow_alpha),
            inset: false,
        })
}

/// 凸起的表面, 用于按钮和滑块: 上亮下暗, 顶部有高光, 下面有一点投影
///
/// `top` 和 `bottom` 是表面上下的颜色
#[must_use]
pub fn raised(element: El, top: Color, bottom: Color) -> El {
    element
        .continuous_corners()
        .fill(bottom)
        .gradient(top, bottom)
        .border_gradient(1.0, Color::WHITE.alpha(0.3), Color::WHITE.alpha(0.04))
        .shadow(2.0, 6.0, Color::BLACK.alpha(0.35))
}

/// 凹下去的槽, 用于滑条的底条和输入框: 顶部暗, 底部边缘受光
#[must_use]
pub fn sunken(element: El) -> El {
    element
        .continuous_corners()
        .fill(Color::BLACK.alpha(0.35))
        .border_gradient(1.0, Color::BLACK.alpha(0.35), Color::WHITE.alpha(0.1))
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 3.0,
            spread: 0.0,
            color: Color::BLACK.alpha(0.5),
            inset: true,
        })
}
