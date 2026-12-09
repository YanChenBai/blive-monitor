use std::ops::RangeInclusive;
use std::rc::Rc;

use rune::{Color, Cursor, El, Orientation, el};

use crate::glass::{raised, sunken};
use crate::theme;

/// 滑块的直径
const KNOB: f32 = 18.0;

/// 轨道的粗细
const TRACK: f32 = 6.0;

/// 滑条的宽度 (横向时是高度), 比滑块大一些方便点中
const THICKNESS: f32 = 24.0;

/// 悬停时滑块变亮的倍数
const HOVER_BRIGHTNESS: f32 = 1.08;

/// 在一个范围里选择数值, 支持拖动, 滚轮和方向键
pub struct Slider {
    /// 元素的标识
    key: String,

    /// 读屏软件读出的名字
    label: String,

    /// 当前的数值
    value: f32,

    /// 可以选择的范围
    range: RangeInclusive<f32>,

    /// 每一步改变多少
    step: f32,

    /// 沿滑动方向的长度
    length: f32,

    /// 是否为竖向, 竖向时上方更大
    is_vertical: bool,
}

impl Slider {
    /// 创建横向滑条, 默认范围 `0..=100`, 步进 1, 长 160
    ///
    /// `label` 给读屏软件用
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: f32) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value,
            range: 0.0..=100.0,
            step: 1.0,
            length: 160.0,
            is_vertical: false,
        }
    }

    /// 设置范围, 长度应该是步进的整数倍
    #[must_use]
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }

    /// 设置步进, 必须大于 0
    ///
    /// 滚轮和方向键每次移动一步
    #[must_use]
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// 设置长度
    #[must_use]
    pub fn length(mut self, length: f32) -> Self {
        self.length = length;
        self
    }

    /// 改成竖向, 上面是最大值
    #[must_use]
    pub fn vertical(mut self) -> Self {
        self.is_vertical = true;
        self
    }

    /// 生成元素
    ///
    /// 数值改变时调用 `on_change`, 拖动中会连续调用
    pub fn build<S: 'static>(self, on_change: impl Fn(&mut S, f32) + 'static) -> El {
        let scale = Rc::new(Scale {
            minimum: *self.range.start(),
            maximum: *self.range.end(),
            step: self.step,
        });
        let value = scale.snap(self.value);
        let on_change = Rc::new(on_change);
        let is_vertical = self.is_vertical;

        let track = self.track(scale.fraction(value));
        let (width, height) = self.oriented(self.length, THICKNESS);
        let orientation = if is_vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };

        let drag = (Rc::clone(&scale), Rc::clone(&on_change));
        let wheel = (Rc::clone(&scale), Rc::clone(&on_change));
        let keyboard = (Rc::clone(&scale), Rc::clone(&on_change));
        let limit = (scale.clone(), on_change);

        el().key(self.key)
            .role("slider")
            .label(self.label)
            .orientation(orientation)
            .range_value(value.into(), scale.minimum.into(), scale.maximum.into())
            .focusable(true)
            .size(width, height)
            .radius(THICKNESS / 2.0)
            .focus_ring(2.0, 0.0, theme::FOCUS)
            .cursor(Cursor::Pointer)
            .hover_brightness(HOVER_BRIGHTNESS)
            .hover_motion(theme::HOVER, theme::HOVER)
            .on_drag(move |state: &mut S, event, _| {
                // 取消时鼠标位置没有意义, 保留最后的数值
                if event.cancelled() {
                    return;
                }

                let position = if is_vertical {
                    1.0 - along(event.y, event.h)
                } else {
                    along(event.x, event.w)
                };
                (drag.1)(state, drag.0.at(position));
            })
            .on_wheel(move |state: &mut S, event, _| {
                // 触摸板抬手后的惯性会让数值继续跑
                if !event.momentum && event.dy != 0.0 {
                    (wheel.1)(state, wheel.0.moved(value, event.dy.signum()));
                }
                true
            })
            .on_step(move |state: &mut S, steps, _| {
                (keyboard.1)(state, keyboard.0.moved(value, steps as f32));
            })
            .on_step_limit(move |state: &mut S, is_maximum, _| {
                (limit.1)(state, limit.0.end(is_maximum));
            })
            .child(track)
    }

    /// 画底条, 已选部分和滑块
    ///
    /// 滑块中心的活动范围两端各留半个滑块
    fn track(&self, fraction: f32) -> El {
        let travel = (self.length - KNOB) * fraction;
        let bar_offset = (THICKNESS - TRACK) / 2.0;
        let knob_offset = (THICKNESS - KNOB) / 2.0;

        let bar = |start: f32, length: f32| {
            let (x, y) = self.oriented(start, bar_offset);
            let (width, height) = self.oriented(length, TRACK);
            el().absolute(x, y).size(width, height).radius(TRACK / 2.0)
        };
        let filled = bar(filled_start_of(self, travel), travel + KNOB / 2.0)
            .fill(theme::ACCENT)
            .gradient(theme::ACCENT_LIGHT, theme::ACCENT);
        let knob_start = if self.is_vertical {
            self.length - KNOB - travel
        } else {
            travel
        };
        let (knob_x, knob_y) = self.oriented(knob_start, knob_offset);
        let knob = el()
            .absolute(knob_x, knob_y)
            .size(KNOB, KNOB)
            .radius(KNOB / 2.0);

        el().w_full()
            .h_full()
            .a11y_hidden()
            .child(sunken(bar(0.0, self.length)))
            .child(filled)
            .child(raised(knob, Color::WHITE, theme::rgb(0xc8c8d0)))
    }

    /// 把"沿滑条方向, 垂直滑条方向"换成"横, 竖"
    fn oriented(&self, along: f32, across: f32) -> (f32, f32) {
        if self.is_vertical {
            (across, along)
        } else {
            (along, across)
        }
    }
}

/// 已选部分的起点: 横向从左端开始, 竖向从滑块中心开始往下
fn filled_start_of(slider: &Slider, travel: f32) -> f32 {
    if slider.is_vertical {
        slider.length - KNOB / 2.0 - travel
    } else {
        0.0
    }
}

/// 数值, 步进和位置之间的换算
struct Scale {
    /// 最小值
    minimum: f32,

    /// 最大值
    maximum: f32,

    /// 每一步改变多少
    step: f32,
}

impl Scale {
    /// 数值在范围里的位置, 从 0 到 1
    fn fraction(&self, value: f32) -> f32 {
        let span = self.maximum - self.minimum;
        if span <= 0.0 {
            return 0.0;
        }

        (value - self.minimum) / span
    }

    /// 位置对应的数值, `position` 从 0 到 1
    fn at(&self, position: f32) -> f32 {
        self.snap(self.minimum + position * (self.maximum - self.minimum))
    }

    /// 移动若干步后的数值
    fn moved(&self, value: f32, steps: f32) -> f32 {
        self.snap(value + steps * self.step)
    }

    /// 范围的一端
    fn end(&self, is_maximum: bool) -> f32 {
        if is_maximum {
            self.maximum
        } else {
            self.minimum
        }
    }

    /// 取最近的一步, 并限制在范围内
    fn snap(&self, value: f32) -> f32 {
        let steps = ((value - self.minimum) / self.step).round();

        (self.minimum + steps * self.step).clamp(self.minimum, self.maximum)
    }
}

/// 鼠标在滑条上的相对位置, 让滑块中心对准鼠标
fn along(offset: f32, length: f32) -> f32 {
    ((offset - KNOB / 2.0) / (length - KNOB).max(1.0)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests;
