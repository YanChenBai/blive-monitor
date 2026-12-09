use rune::{Beat, Color, Easing, El, Sequence, el, row};

/// 柱子的宽度
const BAR_WIDTH: f32 = 3.0;

/// 柱子最高时的高度, 也是图标的高度
const HEIGHT: f32 = 12.0;

/// 一根柱子上下跳一次: 往下移出裁剪范围就显得变矮
///
/// 从半高开始, 不播放动画时也看得出是柱子
const BOUNCE: &[Beat] = &[
    Beat::new(0.0).translate(0.0, 4.0),
    Beat::new(0.25).translate(0.0, 0.0).easing(Easing::EASE_OUT),
    Beat::new(0.7)
        .translate(0.0, 8.0)
        .easing(Easing::EASE_IN_OUT),
    Beat::new(0.95).translate(0.0, 4.0).easing(Easing::EASE_IN),
];

/// 三根柱子的起跳时间各不相同, 看起来像音量在跳
const DELAYS: [f64; 3] = [0.0, 0.3, 0.15];

/// 正在直播的动画图标, 代替"直播中"文字
#[must_use]
pub fn live_indicator(color: Color) -> El {
    let bars = DELAYS.map(|delay| {
        el().w(BAR_WIDTH)
            .h(HEIGHT)
            .radius(BAR_WIDTH / 2.0)
            .fill(color)
            .sequence(Sequence::new(BOUNCE).repeating().delay(delay))
    });

    row()
        .h(HEIGHT)
        .gap(2.0)
        .items_end()
        .clip_rounded(1.0)
        .label("正在直播")
        .children(bars)
}
