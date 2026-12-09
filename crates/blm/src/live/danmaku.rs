//! 一个窗格里正在飞的弹幕。

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use blm_api::Danmaku;
use blm_danmaku::{Track, TrackOptions};
use blm_ui::theme;
use rune::text::measure;
use rune::{Color, Easing, El, LoopSpec, TextStyle, row, text};
use serde::{Deserialize, Serialize};

/// 从右侧出现到完全离开左侧的时间。
const DURATION: Duration = Duration::from_secs(9);

/// 弹幕之间的空隙，算在前一条的宽度里。
const GAP: f32 = 16.0;

/// 鼠标在窗格上时，顶部这么高的区域显示主播名，这里的弹幕暂时隐藏。
const INFO_HEIGHT: f32 = 36.0;

const FONT_WEIGHT: f32 = 700.0;

/// 弹幕的显示设置，每个直播间单独保存。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DanmakuSettings {
    pub(crate) is_visible: bool,

    /// 行数，`1..=10`。
    pub(crate) rows: u8,

    /// 字号，`12..=36`。
    pub(crate) font_size: f32,
}

impl Default for DanmakuSettings {
    fn default() -> Self {
        Self {
            is_visible: true,
            rows: 3,
            font_size: 14.0,
        }
    }
}

/// 排布弹幕并生成元素。动画交给 Rune，飞行期间不需要刷新界面状态。
pub(crate) struct DanmakuLayer {
    settings: DanmakuSettings,
    width: f32,
    height: f32,
    track: Track<()>,
    flying: VecDeque<Flying>,
    epoch: Instant,
    next_id: u64,
}

struct Flying {
    id: u64,
    text: String,
    color: Color,
    is_self: bool,
    style: TextStyle,
    top: f32,
    text_width: f32,

    /// 出现时的窗格宽度。窗格变化后仍按它运动，避免跳动。
    pane_width: f32,
    expires_at: Duration,
}

impl DanmakuLayer {
    pub(crate) fn new(settings: DanmakuSettings) -> Self {
        Self {
            settings,
            width: 0.0,
            height: 0.0,
            track: Track::new(track_options(settings, 0.0, 0.0)),
            flying: VecDeque::new(),
            epoch: Instant::now(),
            next_id: 0,
        }
    }

    pub(crate) fn settings(&self) -> DanmakuSettings {
        self.settings
    }

    pub(crate) fn set_settings(&mut self, settings: DanmakuSettings) {
        self.settings = settings;
        self.rearrange();

        if !settings.is_visible {
            self.flying.clear();
            self.track.clear();
            self.epoch = Instant::now();
        }
    }

    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        (self.width, self.height) = (width, height);
        self.rearrange();
    }

    /// 放不下时丢弃。
    pub(crate) fn push(&mut self, danmaku: Danmaku) {
        if !self.settings.is_visible {
            return;
        }

        let now = self.epoch.elapsed();
        let style = TextStyle::new(self.settings.font_size, FONT_WEIGHT);
        let (text_width, _) = measure(&danmaku.text, &[], style, None);
        let Some(placement) = self.track.push(now, text_width + GAP, ()) else {
            return;
        };

        self.flying.push_back(Flying {
            id: self.next_id,
            text: danmaku.text,
            color: theme::rgb(danmaku.color),
            is_self: danmaku.is_self,
            style,
            top: placement.top,
            text_width: text_width + GAP,
            pane_width: self.width,
            expires_at: now + DURATION,
        });
        self.next_id += 1;
    }

    /// 清掉已经离开的弹幕。只在收到新弹幕时调用，离开的弹幕在画面外，晚一点清没有影响。
    pub(crate) fn remove_expired(&mut self) {
        let now = self.epoch.elapsed();
        while self
            .flying
            .front()
            .is_some_and(|flying| flying.expires_at <= now)
        {
            self.flying.pop_front();
        }
    }

    pub(crate) fn view(&self) -> impl Iterator<Item = El> + '_ {
        self.flying
            .iter()
            .filter(|flying| flying.top + flying.style.size <= self.height)
            .map(Flying::view)
    }

    fn rearrange(&mut self) {
        self.track
            .resize(track_options(self.settings, self.width, self.height));
    }
}

impl Flying {
    fn view(&self) -> El {
        // 滑动的距离以元素宽度为单位，所以外层和窗格一样宽
        let end = -self.text_width / self.pane_width.max(1.0);
        let slide =
            LoopSpec::slide(DURATION.as_secs_f64(), [1.0, 0.0], [end, 0.0]).easing(Easing::LINEAR);
        let content = text(self.text.as_str())
            .font(self.style)
            .color(self.color)
            .text_stroke(1.5, Color::BLACK.alpha(0.7))
            .nowrap();
        // 自己发的加下划线，方便找到
        let content = if self.is_self {
            content.border_sides([0.0, 0.0, 1.5, 0.0], theme::FOREGROUND)
        } else {
            content
        };

        row()
            .key(format!("danmaku/{}", self.id))
            .absolute(0.0, self.top)
            .w(self.pane_width)
            .a11y_hidden()
            .looping(slide)
            .group_opacity(1.0, if self.top < INFO_HEIGHT { 0.0 } else { 1.0 })
            .child(content)
    }
}

fn track_options(settings: DanmakuSettings, width: f32, height: f32) -> TrackOptions {
    TrackOptions {
        width,
        height,
        rows: settings.rows,
        font_size: settings.font_size,
        duration: DURATION,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn danmaku(text: &str) -> Danmaku {
        Danmaku {
            text: text.to_owned(),
            color: 0x00FF_FFFF,
            emoticon_url: None,
            is_self: false,
        }
    }

    #[test]
    fn hidden_layer_drops_danmaku() {
        let mut layer = DanmakuLayer::new(DanmakuSettings {
            is_visible: false,
            ..DanmakuSettings::default()
        });
        layer.resize(640.0, 360.0);
        layer.push(danmaku("你好"));
        assert_eq!(layer.view().count(), 0);
    }

    #[test]
    fn simultaneous_danmaku_fill_only_the_configured_rows() {
        let mut layer = DanmakuLayer::new(DanmakuSettings::default());
        layer.resize(640.0, 360.0);
        for _ in 0..5 {
            layer.push(danmaku("你好"));
        }
        assert_eq!(layer.view().count(), 3);
    }
}
