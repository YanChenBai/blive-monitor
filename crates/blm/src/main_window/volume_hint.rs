//! 在画面上滚动滚轮调音量, 并在画面中间短暂显示调到了多少

use std::time::Duration;

use blm_ui::{Glass, glass, icons, theme};
use rune::{El, Transition, Tx, WheelEvent, icon, row, text};

use super::{MainWindow, lives_mut};
use crate::live::{Live, LiveId};

/// 滚一格改变的音量
const VOLUME_STEP: f32 = 5.0;

/// 触控板连续滚动这么多点才算一格, 它每次只报很小的距离
const PRECISE_NOTCH: f32 = 40.0;

/// 停止滚动后提示还留多久
const HINT_DURATION: Duration = Duration::from_millis(900);

/// 提示里图标的大小
const HINT_ICON: f32 = 18.0;

/// 画面中间的音量提示
pub(super) struct VolumeHint {
    /// 显示在哪个直播上
    live_id: LiveId,

    /// 什么时候隐藏, [`MainWindow::now`] 的秒数
    hides_at: f64,

    /// 触控板滚过但还不够一格的距离, 点
    rest: f32,
}

impl MainWindow {
    /// 在画面或音量按钮上滚动滚轮: 调这个直播的音量并显示提示
    ///
    /// 返回 `true` 表示处理了, 不再交给外层
    pub(super) fn wheel_volume(&mut self, live_id: LiveId, event: WheelEvent, tx: &mut Tx) -> bool {
        // 触控板松手后的惯性滚动不算, 免得音量自己一直变
        if event.momentum || event.dy == 0.0 {
            return true;
        }

        let rest = match &self.volume_hint {
            Some(hint) if hint.live_id == live_id => hint.rest,
            _ => 0.0,
        };
        let (notches, rest) = notches(event, rest);
        // 调音量不需要后台服务, 不用 `with_live`
        let live = lives_mut(&mut self.panes, &mut self.popouts).find(|live| live.id == live_id);
        if let Some(live) = live
            && notches != 0.0
        {
            live.change_volume(notches * VOLUME_STEP);
        }

        let hides_at = self.now() + HINT_DURATION.as_secs_f64();
        tx.wake_after(HINT_DURATION);
        self.volume_hint = Some(VolumeHint {
            live_id,
            hides_at,
            rest,
        });

        true
    }

    /// 到时间就隐藏提示, 隐藏了返回 `true`
    pub(super) fn poll_volume_hint(&mut self, seconds: f64) -> bool {
        self.volume_hint
            .take_if(|hint| hint.hides_at <= seconds)
            .is_some()
    }
}

/// 这次滚动算几格, 以及剩下不够一格的距离
///
/// 鼠标滚轮每次一格; 触控板把距离攒起来, 够一格才算
fn notches(event: WheelEvent, rest: f32) -> (f32, f32) {
    if !event.precise {
        return (event.dy.signum(), 0.0);
    }

    let total = rest + event.dy;
    let notches = (total / PRECISE_NOTCH).trunc();

    (notches, total - notches * PRECISE_NOTCH)
}

/// 正在调这个直播的音量时, 画面中间的提示
pub(super) fn view(window: &MainWindow, live: &Live) -> Option<El> {
    let hint = window.volume_hint.as_ref()?;
    if hint.live_id != live.id {
        return None;
    }

    let volume = live.volume();
    let glyph = if volume == 0 {
        &icons::VOLUME_OFF
    } else {
        &icons::VOLUME
    };
    let content = row()
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .items_center()
        .radius(theme::RADIUS_POPOVER)
        .child(icon(glyph, HINT_ICON).color(theme::FOREGROUND))
        .child(
            text(volume.to_string())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND),
        );

    Some(
        row()
            .key("volume-hint")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .transition(Transition::opacity())
            .transition_motion(theme::ENTER, theme::EXIT)
            .child(glass(content, Glass::Regular)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_wheel_moves_one_notch_per_event() {
        assert_eq!(notches(WheelEvent::new(0.0, 120.0), 0.0), (1.0, 0.0));
    }

    #[test]
    fn small_trackpad_scroll_is_saved_for_later() {
        let event = WheelEvent::new(0.0, 15.0).precise(true);
        assert_eq!(notches(event, 0.0), (0.0, 15.0));
    }

    #[test]
    fn trackpad_scroll_counts_a_notch_when_enough_is_saved() {
        let event = WheelEvent::new(0.0, 15.0).precise(true);
        assert_eq!(notches(event, 30.0), (1.0, 5.0));
    }

    #[test]
    fn trackpad_scroll_down_lowers_the_volume() {
        let event = WheelEvent::new(0.0, -45.0).precise(true);
        assert_eq!(notches(event, 0.0), (-1.0, -5.0));
    }
}
