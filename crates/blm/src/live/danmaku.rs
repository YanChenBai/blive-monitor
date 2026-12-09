use std::collections::VecDeque;
use std::time::{Duration, Instant};

use blm_api::Danmaku;
use blm_danmaku::{Track, TrackOptions};
use blm_ui::theme;
use rune::text::measure;
use rune::{Color, Easing, El, LoopSpec, TextStyle, row, text};

use super::DanmakuSettings;

/// 从右侧出现到完全离开左侧的时间
const DURATION: Duration = Duration::from_secs(9);

/// 飞完之后再留这么久才删除
///
/// 动画按界面的时钟走, 界面忙的时候会比系统时间慢; 按系统时间准时删除,
/// 慢下来的弹幕会在半路突然消失. 飞完的弹幕停在画面左边外面, 多留一会看不见
const LINGER: Duration = Duration::from_secs(5);

/// 弹幕之间的空隙, 算在前一条的宽度里
const GAP: f32 = 16.0;

/// 弹幕的字重, 粗体在画面上更清楚
const FONT_WEIGHT: f32 = 700.0;

/// 排布弹幕并生成元素
///
/// 动画交给 Rune, 飞行期间不需要刷新界面状态
pub(crate) struct DanmakuLayer {
    /// 当前的显示设置
    settings: DanmakuSettings,

    /// 窗格的宽度
    width: f32,

    /// 窗格的高度
    height: f32,

    /// 决定每条弹幕放在哪一行
    track: Track<()>,

    /// 正在显示的弹幕, 按出现的先后排列
    flying: VecDeque<Flying>,

    /// 弹幕时间的起点
    epoch: Instant,

    /// 下一条弹幕的标识
    next_id: u64,
}

/// 一条正在移动的弹幕
struct Flying {
    /// 元素的稳定标识
    id: u64,

    /// 弹幕的文字
    text: String,

    /// 弹幕的颜色
    color: Color,

    /// 是不是当前账号发的
    is_self: bool,

    /// 出现时的字体, 之后修改设置不影响它
    style: TextStyle,

    /// 距窗格顶部的距离
    top: f32,

    /// 文字的宽度, 包括后面的空隙
    text_width: f32,

    /// 出现时的窗格宽度
    ///
    /// 窗格变化后仍按它运动, 避免跳动
    pane_width: f32,

    /// 完全离开的时间, 从 `epoch` 算起
    expires_at: Duration,
}

impl DanmakuLayer {
    /// 创建空的弹幕层, 知道窗格大小之前不显示弹幕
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

    /// 当前的显示设置
    pub(crate) fn settings(&self) -> DanmakuSettings {
        self.settings
    }

    /// 修改设置, 隐藏时立即清空
    pub(crate) fn set_settings(&mut self, settings: DanmakuSettings) {
        self.settings = settings;
        self.rearrange();

        if !settings.is_visible {
            self.flying.clear();
            self.track.clear();
            self.epoch = Instant::now();
        }
    }

    /// 窗格大小改变, 单位是逻辑像素
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        (self.width, self.height) = (width, height);
        self.rearrange();
    }

    /// 放不下时丢弃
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
            expires_at: now + DURATION + LINGER,
        });
        self.next_id += 1;
    }

    /// 清掉已经离开的弹幕
    ///
    /// 只在收到新弹幕时调用, 离开的弹幕在画面外, 晚一点清没有影响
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

    /// 正在显示的弹幕, 不包括超出窗格底部的
    pub(crate) fn view(&self) -> impl Iterator<Item = El> + '_ {
        self.flying
            .iter()
            .filter(|flying| flying.top + flying.style.size <= self.height)
            .map(Flying::view)
    }

    /// 按当前的设置和大小更新轨道
    fn rearrange(&mut self) {
        self.track
            .resize(track_options(self.settings, self.width, self.height));
    }
}

impl Flying {
    /// 从右向左移动的文字
    fn view(&self) -> El {
        // 滑动的距离以元素宽度为单位, 所以外层和窗格一样宽
        let end = -self.text_width / self.pane_width.max(1.0);
        let slide =
            LoopSpec::slide(DURATION.as_secs_f64(), [1.0, 0.0], [end, 0.0]).easing(Easing::LINEAR);
        let content = text(self.text.as_str())
            .font(self.style)
            .color(self.color)
            .text_stroke(1.5, Color::BLACK.alpha(0.7))
            .nowrap();
        // 自己发的加下划线, 方便找到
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
            // 只飞一次: 一直循环的话, 界面追赶落下的时间时会绕回开头
            .loop_times(1)
            .child(content)
    }
}

/// 轨道计算需要的参数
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

    /// 一条普通的白色弹幕
    fn danmaku(text: &str) -> Danmaku {
        Danmaku {
            text: text.to_owned(),
            color: 0x00FF_FFFF,
            emoticon_url: None,
            inline_emoticons: Vec::new(),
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

    /// 同时到达的弹幕超过行数时, 多出来的丢弃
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
