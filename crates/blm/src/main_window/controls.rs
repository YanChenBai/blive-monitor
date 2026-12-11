use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use blm_ui::{capsule, capsule_button, capsule_text, icon_button, icons, theme};
use rune::text::measure;
use rune::{El, Tx, row, spacer};

use self::fit::{Optional, Sizes};
use super::flyout::{self, Kind};
use super::{MainWindow, Overlay, composer, pane};
use crate::live::{Live, LiveId, Playback};

mod fit;

/// 窗格比这窄时不显示开播时长
const TIME_MIN_WIDTH: f32 = 480.0;

/// 时长两边的空白, 和胶囊里的文字一致
const TIME_PADDING: f32 = 8.0;

/// 比全是 0 的宽度多留的空间, 有的数字比 0 宽一点
const TIME_SLACK: f32 = 4.0;

/// 清晰度按钮文字两边的空白, 和胶囊里的文字按钮一致
const QUALITY_PADDING: f32 = 12.0;

/// 胶囊和窗格边缘的距离
const MARGIN: f32 = 10.0;

/// 控制条的高度, 包括下方的空白
pub(super) const HEIGHT: f32 = theme::CAPSULE + MARGIN * 2.0;

/// 鼠标停下这么久后隐藏控件, 单位是秒
const HIDE_DELAY: f64 = 2.5;

/// 鼠标停在画面上一段时间后隐藏控件, 动一下就重新出现
#[derive(Default)]
pub(super) struct AutoHide {
    /// 最近一次移动鼠标的时间
    moved_at: f64,

    /// 控件已经隐藏
    is_hidden: bool,

    /// 鼠标在控件上, 这时不隐藏
    is_on_controls: bool,
}

impl AutoHide {
    /// 控件是否已经隐藏
    pub(super) fn is_hidden(&self) -> bool {
        self.is_hidden
    }

    /// 鼠标移动了, 控件原本隐藏时返回 `true`
    pub(super) fn pointer_moved(&mut self, seconds: f64) -> bool {
        self.moved_at = seconds;

        std::mem::take(&mut self.is_hidden)
    }

    /// 到时间就隐藏, 隐藏了返回 `true`
    ///
    /// `can_hide` 为假时说明有面板, 输入框或弹层开着, 不隐藏, 并且算作在操作:
    /// 关掉弹层后重新计时, 不会因为弹层开着时已经到时间而马上隐藏
    pub(super) fn poll(&mut self, seconds: f64, can_hide: bool) -> bool {
        if !can_hide {
            self.moved_at = seconds;
            return false;
        }

        let is_due = seconds >= self.moved_at + HIDE_DELAY;
        if self.is_hidden || self.is_on_controls || !is_due {
            return false;
        }

        self.is_hidden = true;

        true
    }
}

/// 鼠标在 `element` 上移动时, 重新显示自动隐藏了的控件
///
/// 主窗口和独立窗口都要有; 少了它, 控件隐藏后在这个窗口里移动鼠标也不会出来, 也点不到
pub(super) fn reveal_on_move(element: El) -> El {
    element.on_pointer_move_local(|window: &mut MainWindow, _, tx: &mut Tx| {
        // 大多数移动不改变界面, 不需要重新生成
        if !window.auto_hide.pointer_moved(window.now()) {
            tx.live_only();
        }
    })
}

/// 生成控制条
///
/// 左边是播放控制, 中间是发弹幕的输入框, 右边是声音, 弹幕和清晰度
///
/// `width` 是窗格的宽度
pub(super) fn view(window: &MainWindow, live_id: LiveId, live: &Live, width: f32) -> El {
    let time = live
        .started_at
        .filter(|_| width >= TIME_MIN_WIDTH)
        .map(|started_at| format_elapsed(elapsed_since(started_at)));
    let quality = quality_button(live_id, live);
    let sizes = Sizes {
        time: time.as_deref().map(time_width),
        quality: quality
            .is_some()
            .then(|| quality_width(live.quality_name())),
        has_compose: false,
        margin: MARGIN,
    };

    // 先试着把输入框放进控制条, 只能去掉时长和清晰度; 放不下就换成发弹幕按钮
    let beside_input = fit::kept(width - composer::MIN_BAR_WIDTH - MARGIN, &sizes);
    let is_inline = fit::keeps_essentials(&beside_input);
    let kept = if is_inline {
        beside_input
    } else {
        let sizes = Sizes {
            has_compose: true,
            ..sizes
        };
        fit::kept(width, &sizes)
    };
    let has = |part: Optional| kept.contains(&part);
    let compose = composer::compose_button(live_id, live, is_inline);

    let playback = [Some(pause_button(live_id, live))]
        .into_iter()
        .chain([
            has(Optional::Refresh).then(|| refresh_button(live_id)),
            time.filter(|_| has(Optional::Time))
                .zip(sizes.time)
                .map(|(time, width)| time_view(&time, width)),
        ])
        .flatten();
    let settings = [
        compose,
        has(Optional::Volume).then(|| volume_button(live_id, live)),
        has(Optional::Danmaku).then(|| danmaku_button(live_id, live)),
        quality.filter(|_| has(Optional::Quality)),
    ]
    .into_iter()
    .flatten();

    let input = composer::view(window, live_id, live, is_inline);
    let shown = if window.auto_hide.is_hidden { 0.0 } else { 1.0 };
    let on_controls = |window: &mut MainWindow, is_inside, _: &mut Tx| {
        window.auto_hide.is_on_controls = is_inside;
    };

    row()
        .key("controls")
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(HEIGHT)
        .items_end()
        .padding(MARGIN)
        .gap(MARGIN)
        .group_opacity(rest_opacity(window, live_id), shown)
        .hover_motion(theme::ENTER, theme::EXIT)
        .opacity_motion(theme::ENTER)
        .child(capsule(key(live_id, "playback"), playback).on_hover_change(on_controls))
        .child(spacer())
        .children(input.map(|input| input.on_hover_change(on_controls)))
        .child(spacer())
        .child(capsule(settings_key(live_id), settings).on_hover_change(on_controls))
}

/// 鼠标不在画面上时控件的不透明度
///
/// 正在输入, 或者开着输入框旁边的弹层时一直显示. 鼠标在画面上时也算显示:
/// 弹层打开会拿走悬停, 如果这时才把它从 0 改成 1, 合成器会从 0 开始渐变, 控件闪一下
pub(super) fn rest_opacity(window: &MainWindow, live_id: LiveId) -> f32 {
    let is_typing = window.composer.is_focused_in(live_id) || has_composer_popover(window, live_id);
    let is_pointer_here = window.hovered == Some(live_id) && !window.auto_hide.is_hidden;

    if is_typing || is_pointer_here {
        1.0
    } else {
        0.0
    }
}

/// 窗格里是否开着输入, 表情或切换账号的弹层
fn has_composer_popover(window: &MainWindow, live_id: LiveId) -> bool {
    matches!(
        window.overlay,
        Some(
            Overlay::Composer { live_id: open, .. }
                | Overlay::Emoticons { live_id: open, .. }
                | Overlay::Senders { live_id: open, .. }
        ) if open == live_id
    )
}

/// 暂停或继续
fn pause_button(live_id: LiveId, live: &Live) -> El {
    let (glyph, label) = if live.playback == Playback::Paused {
        (&icons::PLAY, "继续")
    } else {
        (&icons::PAUSE, "暂停")
    };

    icon_button(key(live_id, "pause"), glyph, label).on_press(move |window: &mut MainWindow| {
        window.with_live(live_id, Live::toggle_paused);
    })
}

/// 重新连接, 跳到最新画面
fn refresh_button(live_id: LiveId) -> El {
    icon_button(key(live_id, "refresh"), &icons::REFRESH, "刷新").on_press(
        move |window: &mut MainWindow| {
            window.with_live(live_id, Live::refresh);
        },
    )
}

/// 点击静音, 滚轮调音量, 悬停显示滑条
fn volume_button(live_id: LiveId, live: &Live) -> El {
    let (glyph, label) = if live.volume() == 0 {
        (&icons::VOLUME_OFF, "取消静音")
    } else {
        (&icons::VOLUME, "静音")
    };
    let button = icon_button("", glyph, label)
        .on_press(move |window: &mut MainWindow| {
            window.with_live(live_id, |live, _| live.toggle_muted());
        })
        .on_wheel(move |window: &mut MainWindow, event, tx| {
            window.wheel_volume(live_id, event, tx)
        });

    flyout::anchor(button, live_id, Kind::Volume)
}

/// 点击开关弹幕, 悬停显示设置
fn danmaku_button(live_id: LiveId, live: &Live) -> El {
    let is_visible = live.danmaku.settings().is_visible;
    let label = if is_visible {
        "关闭弹幕"
    } else {
        "打开弹幕"
    };
    let button = icon_button("", &icons::DANMAKU, label)
        .opacity(if is_visible { 1.0 } else { 0.5 })
        .on_press(move |window: &mut MainWindow| {
            flyout::change_danmaku(window, live_id, |settings| {
                settings.is_visible = !settings.is_visible;
            });
        });

    flyout::anchor(button, live_id, Kind::Danmaku)
}

/// 还没有拿到清晰度列表时不显示
fn quality_button(live_id: LiveId, live: &Live) -> Option<El> {
    if live.quality_options().is_empty() {
        return None;
    }

    let name = live.quality_name();
    let button = capsule_button("", name).label(format!("清晰度：{name}"));

    Some(flyout::anchor(button, live_id, Kind::Quality))
}

/// 右边设置胶囊的标识, 窄窗格的输入框和它右边对齐
pub(super) fn settings_key(live_id: LiveId) -> String {
    key(live_id, "settings")
}

/// 按钮的标识, 同一个窗格内不重复
fn key(live_id: LiveId, name: &str) -> String {
    format!("{}/{name}", pane::hover_group(live_id))
}

/// 从开播到现在的时间
fn elapsed_since(started_at: u64) -> Duration {
    // 本机时间可能比服务器慢, 这时当作刚开播
    SystemTime::now()
        .duration_since(UNIX_EPOCH + Duration::from_secs(started_at))
        .unwrap_or_default()
}

/// 开播时长, 宽度固定, 数字跳动时旁边的按钮不跟着动
///
/// 用等宽数字; 字体不支持时, 按全是 0 的宽度占位
fn time_view(label: &str, width: f32) -> El {
    capsule_text(label)
        .font_features([(*b"tnum", 1)])
        .min_w(width)
}

/// 时长占的宽度: 按全是 0 的宽度算, 数字变化时不跟着变
fn time_width(label: &str) -> f32 {
    static ONE_DIGIT_HOUR: OnceLock<f32> = OnceLock::new();
    static TWO_DIGIT_HOUR: OnceLock<f32> = OnceLock::new();
    static THREE_DIGIT_HOUR: OnceLock<f32> = OnceLock::new();

    let measure_padded = |placeholder: &str| {
        let (width, _) = measure(placeholder, &[], theme::TEXT_STRONG, None);
        width + TIME_SLACK + TIME_PADDING * 2.0
    };

    // 常见开播时长格式为 `H:MM:SS` / `HH:MM:SS` / `HHH:MM:SS`, 缓存占位宽度避免每帧排版
    match label.len() {
        7 => *ONE_DIGIT_HOUR.get_or_init(|| measure_padded("0:00:00")),
        8 => *TWO_DIGIT_HOUR.get_or_init(|| measure_padded("00:00:00")),
        9 => *THREE_DIGIT_HOUR.get_or_init(|| measure_padded("000:00:00")),
        _ => {
            let placeholder: String = label
                .chars()
                .map(|character| {
                    if character.is_ascii_digit() {
                        '0'
                    } else {
                        character
                    }
                })
                .collect();
            measure_padded(&placeholder)
        }
    }
}

/// 清晰度按钮的宽度, 和 [`capsule_button`] 的文字和边距一致
fn quality_width(name: &str) -> f32 {
    let (width, _) = measure(name, &[], theme::TEXT_STRONG, None);

    width + QUALITY_PADDING * 2.0
}

/// 显示为 `时:分:秒`, 超过一天时小时继续增加
fn format_elapsed(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();

    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_hide_after_the_pointer_rests() {
        let mut auto_hide = AutoHide::default();
        auto_hide.pointer_moved(10.0);
        assert!(auto_hide.poll(10.0 + HIDE_DELAY, true));
    }

    #[test]
    fn controls_stay_while_the_pointer_is_moving() {
        let mut auto_hide = AutoHide::default();
        auto_hide.pointer_moved(10.0);
        assert!(!auto_hide.poll(11.0, true));
    }

    #[test]
    fn controls_stay_while_something_is_open() {
        let mut auto_hide = AutoHide::default();
        assert!(!auto_hide.poll(HIDE_DELAY, false));
    }

    /// 弹层开了很久, 关掉以后从头计时
    #[test]
    fn controls_wait_again_after_a_popover_closes() {
        let mut auto_hide = AutoHide::default();
        auto_hide.poll(HIDE_DELAY * 4.0, false);
        assert!(!auto_hide.poll(HIDE_DELAY * 4.0 + 1.0, true));
    }

    #[test]
    fn moving_the_pointer_shows_hidden_controls() {
        let mut auto_hide = AutoHide::default();
        auto_hide.poll(HIDE_DELAY, true);
        assert!(auto_hide.pointer_moved(HIDE_DELAY + 1.0));
    }

    #[test]
    fn elapsed_time_keeps_counting_past_a_day() {
        let elapsed = Duration::from_secs(25 * 3600 + 61);
        assert_eq!(format_elapsed(elapsed), "25:01:01");
    }
}
