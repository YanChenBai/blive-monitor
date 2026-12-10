//! 只有深色一套主题, 所以直接用常量

use rune::{Color, Curve, Easing, HelpLook, Shadow, Spring, TextStyle};

/// 页面背景
pub const BACKGROUND: Color = rgb(0x09090b);

/// 比背景高一层的卡片, 也用于列表项的悬停
pub const CARD: Color = rgb(0x18181b);

/// 边框和分隔线
pub const BORDER: Color = rgb(0x27272a);

/// 悬停和选中的底色
pub const HIGHLIGHT: Color = rgb(0x27272a);

/// 正文
pub const FOREGROUND: Color = rgb(0xfafafa);

/// 次要文字
pub const MUTED: Color = rgb(0xa1a1aa);

/// 比次要文字更弱, 用于占位和空窗格
pub const FAINT: Color = rgb(0x71717a);

/// 浅色按钮上的文字
pub const INVERSE: Color = rgb(0x18181b);

/// 正在直播
pub const LIVE: Color = rgb(0xe2588d);

/// 强调色, 用于滑条已选的部分和选中标记, 取 B 站的粉色
pub const ACCENT: Color = rgb(0xfb7299);

/// 强调色的亮面, 和 [`ACCENT`] 组成上亮下暗的渐变
pub const ACCENT_LIGHT: Color = rgb(0xff9dbb);

/// 正在播放的标记, 和直播中的粉色区分开
pub const PLAYING: Color = rgb(0x4ade80);

/// 玻璃的底色, 叠在模糊后的画面上
pub const GLASS: Color = rgb(0x1c1c22);

/// 错误和不能撤销的操作
pub const DANGER: Color = rgb(0xf87171);

/// 关闭窗口按钮的悬停底色, 和系统一致
pub const CLOSE: Color = rgb(0xc42b1c);

/// 键盘焦点的外框
pub const FOCUS: Color = rgb(0xd4d4d8);

/// 画面上的控件悬停时的底色, 透出后面的画面
pub const VIDEO_HIGHLIGHT: Color = Color {
    a: 0.2,
    ..Color::WHITE
};

/// 玻璃上的列表项悬停时的底色
pub const HOVER_FILL: Color = Color {
    a: 0.07,
    ..Color::WHITE
};

/// 悬停时浮出的亮边, 让悬停的一块像一片薄玻璃
pub const HOVER_RIM: Color = Color {
    a: 0.14,
    ..Color::WHITE
};

/// 模态框后面的遮罩, 后面的画面还会模糊, 所以不用太暗
pub const SCRIM: Color = Color {
    a: 0.35,
    ..Color::BLACK
};

/// 弹层和模态框的阴影
pub const SHADOW: Color = Color {
    a: 0.6,
    ..Color::BLACK
};

/// 正文字号
pub const TEXT: TextStyle = TextStyle::new(13.0, 400.0);

/// 正文字号, 加粗
pub const TEXT_STRONG: TextStyle = TextStyle::new(13.0, 600.0);

/// 辅助信息
pub const TEXT_SMALL: TextStyle = TextStyle::new(12.0, 400.0);

/// 模态框标题
pub const TEXT_TITLE: TextStyle = TextStyle::new(16.0, 600.0);

/// 输入框和列表项的圆角; 按钮是胶囊形, 不用它
///
/// 等于弹层圆角减去弹层内边距, 列表项的角和弹层的角同心
pub const RADIUS: f32 = RADIUS_POPOVER - POPOVER_PADDING;

/// 弹层的内边距
pub const POPOVER_PADDING: f32 = 6.0;

/// 弹层的圆角
pub const RADIUS_POPOVER: f32 = 18.0;

/// 模态框的圆角
pub const RADIUS_MODAL: f32 = 24.0;

/// 图标按钮的边长, 按钮是圆形
pub const ICON_BUTTON: f32 = 32.0;

/// 图标的默认边长
pub const ICON: f32 = 18.0;

/// 胶囊里元素和边缘的距离
pub const CAPSULE_PADDING: f32 = 3.0;

/// 胶囊里相邻元素的距离
pub const CAPSULE_GAP: f32 = 2.0;

/// 胶囊的粗细, 正好放下一排圆形图标按钮
pub const CAPSULE: f32 = ICON_BUTTON + CAPSULE_PADDING * 2.0;

/// 悬停和按下的反馈
pub const HOVER: Curve = Curve::tween(0.08, Easing::EASE_OUT);

/// 菜单, 弹层和侧栏出现
pub const ENTER: Curve = Curve::tween(0.12, Easing::EASE_OUT);

/// 菜单, 弹层和侧栏消失, 比出现快
pub const EXIT: Curve = Curve::tween(0.08, Easing::EASE_IN);

/// 弹层和模态框弹出, 先快后慢, 不回弹
pub const POP: Spring = Spring::new(0.12, 0.0);

/// 窗格移动和缩放, 不回弹
pub const PANE: Spring = Spring::new(0.16, 0.0);

/// 悬停提示的外观, 和弹层一样是深色玻璃, 离按钮远一点, 不挡住旁边的按钮
///
/// 在 `view` 里用 [`rune::Cx::help_look`] 设置
#[must_use]
pub fn help_look() -> HelpLook {
    HelpLook::system(true)
        .fill(GLASS.alpha(0.94))
        .ink(FOREGROUND)
        .ring(1.0, Color::WHITE.alpha(0.16))
        .radius(RADIUS)
        .padding(10.0, 6.0)
        .font(TEXT_SMALL)
        .gap(8.0)
        .fade(0.08, 0.06, 0.96)
        .shadows([Shadow {
            x: 0.0,
            y: 6.0,
            blur: 18.0,
            spread: 0.0,
            color: SHADOW,
            inset: false,
        }])
}

/// 把 `0xRRGGBB` 换成 Rune 使用的线性颜色
#[must_use]
pub const fn rgb(hex: u32) -> Color {
    let [_, red, green, blue] = hex.to_be_bytes();

    Color {
        r: linear(red),
        g: linear(green),
        b: linear(blue),
        a: 1.0,
    }
}

/// sRGB 转线性
///
/// 标准库的 `powf` 不能在编译期使用, 所以用牛顿法求五次方根
const fn linear(channel: u8) -> f32 {
    let value = channel as f64 / 255.0;
    if value <= 0.04045 {
        return (value / 12.92) as f32;
    }

    let base = (value + 0.055) / 1.055;
    let mut root = 1.0;
    let mut iteration = 0;
    while iteration < 32 {
        root -= (root - base / (root * root * root * root)) / 5.0;
        iteration += 1;
    }

    // 指数 2.4 等于 2 加上两个五分之一
    (base * base * root * root) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 编译期的颜色换算和 Rune 运行时的结果一致
    #[test]
    fn rgb_matches_runtime_conversion() {
        for hex in [0x09090b, 0x27272a, 0xe2588d, 0xfafafa] {
            assert_eq!(rgb(hex).hex(), format!("#{hex:06x}ff"));
        }
    }
}
