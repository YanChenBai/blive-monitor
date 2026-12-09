use std::time::{Duration, SystemTime, UNIX_EPOCH};

use blm_layout::PaneId;
use blm_ui::{capsule, capsule_button, capsule_text, icon_button, icons, theme};
use rune::{El, Tx, row, spacer, text};

use super::flyout::{self, Kind};
use super::{MainWindow, pane};
use crate::live::{Live, Playback};

/// 窗格比这窄时不显示开播时长
const TIME_MIN_WIDTH: f32 = 480.0;

/// 窗格比这窄时只显示头像, 不显示名字
const NAME_MIN_WIDTH: f32 = 360.0;

/// 名字最多占的宽度, 更长时截断
const NAME_MAX_WIDTH: f32 = 140.0;

/// 主播头像的大小, 比按钮小一圈
const AVATAR: f32 = 26.0;

/// 胶囊和窗格边缘的距离
const MARGIN: f32 = 10.0;

/// 控制条的高度, 包括下方的空白
pub(super) const HEIGHT: f32 = theme::CAPSULE + MARGIN * 2.0;

/// 滚轮每次改变的音量
const VOLUME_STEP: f32 = 5.0;

/// 生成控制条
///
/// 左边是主播和播放控制, 右边是声音, 弹幕和清晰度
///
/// `width` 是窗格的宽度
pub(super) fn view(window: &MainWindow, pane: PaneId, live: &Live, width: f32) -> El {
    let time = live
        .started_at
        .filter(|_| width >= TIME_MIN_WIDTH)
        .map(|started_at| capsule_text(format_elapsed(elapsed_since(started_at))));
    let streamer = streamer_view(window, live, width);
    let playback = streamer
        .into_iter()
        .chain([pause_button(pane, live), refresh_button(pane)])
        .chain(time);
    let settings = [
        compose_button(pane),
        volume_button(pane, live),
        danmaku_button(pane, live),
    ]
    .into_iter()
    .chain(quality_button(pane, live));

    row()
        .key("controls")
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(HEIGHT)
        .items_end()
        .padding(MARGIN)
        .group_opacity(0.0, 1.0)
        .hover_motion(theme::ENTER, theme::EXIT)
        .child(capsule(key(pane, "playback"), playback))
        .child(spacer())
        .child(capsule(key(pane, "settings"), settings))
}

/// 主播头像和名字, 悬停显示直播间标题; 还没有拿到直播间信息时不显示
///
/// 放在画面底部而不是顶部, 不挡住最上面几行弹幕
fn streamer_view(window: &MainWindow, live: &Live, width: f32) -> Option<El> {
    let room = live.room.as_ref()?;
    let name = (width >= NAME_MIN_WIDTH).then(|| {
        text(room.name.as_str())
            .font(theme::TEXT_STRONG)
            .color(theme::FOREGROUND)
            .truncate()
            .max_w(NAME_MAX_WIDTH)
    });

    Some(
        row()
            .key("streamer")
            .items_center()
            .gap(8.0)
            .pr(6.0)
            .help(room.title.as_str())
            .child(window.avatar(room, AVATAR))
            .children(name),
    )
}

/// 暂停或继续
fn pause_button(pane: PaneId, live: &Live) -> El {
    let (glyph, label) = if live.playback == Playback::Paused {
        (&icons::PLAY, "继续")
    } else {
        (&icons::PAUSE, "暂停")
    };

    icon_button(key(pane, "pause"), glyph, label).on_press(move |window: &mut MainWindow| {
        window.with_live(pane, Live::toggle_paused);
    })
}

/// 重新连接, 跳到最新画面
fn refresh_button(pane: PaneId) -> El {
    icon_button(key(pane, "refresh"), &icons::REFRESH, "刷新").on_press(
        move |window: &mut MainWindow| {
            window.with_live(pane, Live::refresh);
        },
    )
}

/// 打开发弹幕的输入框, 没有登录时打开登录窗口
fn compose_button(pane: PaneId) -> El {
    icon_button(key(pane, "compose"), &icons::COMPOSE, "发弹幕 (Enter)")
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| window.open_composer(pane, tx))
}

/// 点击静音, 滚轮调音量, 悬停显示滑条
fn volume_button(pane: PaneId, live: &Live) -> El {
    let (glyph, label) = if live.volume() == 0 {
        (&icons::VOLUME_OFF, "取消静音")
    } else {
        (&icons::VOLUME, "静音")
    };
    let button = icon_button("", glyph, label)
        .on_press(move |window: &mut MainWindow| {
            window.with_live(pane, |live, _| live.toggle_muted());
        })
        .on_wheel(move |window: &mut MainWindow, event, _| {
            if !event.momentum && event.dy != 0.0 {
                window.with_live(pane, |live, _| {
                    live.change_volume(event.dy.signum() * VOLUME_STEP);
                });
            }
            true
        });

    flyout::anchor(button, pane, Kind::Volume)
}

/// 点击开关弹幕, 悬停显示设置
fn danmaku_button(pane: PaneId, live: &Live) -> El {
    let is_visible = live.danmaku.settings().is_visible;
    let label = if is_visible {
        "关闭弹幕"
    } else {
        "打开弹幕"
    };
    let button = icon_button("", &icons::DANMAKU, label)
        .opacity(if is_visible { 1.0 } else { 0.5 })
        .on_press(move |window: &mut MainWindow| {
            flyout::change_danmaku(window, pane, |settings| {
                settings.is_visible = !settings.is_visible;
            });
        });

    flyout::anchor(button, pane, Kind::Danmaku)
}

/// 还没有拿到清晰度列表时不显示
fn quality_button(pane: PaneId, live: &Live) -> Option<El> {
    if live.quality_options().is_empty() {
        return None;
    }

    let name = live.quality_name();
    let button = capsule_button("", name).label(format!("清晰度：{name}"));

    Some(flyout::anchor(button, pane, Kind::Quality))
}

/// 按钮的标识, 同一个窗格内不重复
fn key(pane: PaneId, name: &str) -> String {
    format!("{}/{name}", pane::hover_group(pane))
}

/// 从开播到现在的时间
fn elapsed_since(started_at: u64) -> Duration {
    // 本机时间可能比服务器慢, 这时当作刚开播
    SystemTime::now()
        .duration_since(UNIX_EPOCH + Duration::from_secs(started_at))
        .unwrap_or_default()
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
    fn elapsed_time_keeps_counting_past_a_day() {
        let elapsed = Duration::from_secs(25 * 3600 + 61);
        assert_eq!(format_elapsed(elapsed), "25:01:01");
    }
}
