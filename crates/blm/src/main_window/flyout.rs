use std::time::Duration;

use blm_api::Quality;
use blm_ui::{
    ButtonKind, Slider, block_button, disabled, list_item, menu_panel, selected, setting_slider,
    surface, theme,
};
use rune::{Align, El, Side, Tx, col, text};

use super::{MainWindow, pane};
use crate::live::{DANMAKU_FONT_SIZE, DANMAKU_ROWS, DanmakuSettings, Live, LiveId};

/// 面板和按钮之间的距离
const GAP: f32 = 12.0;

/// 竖向滑条的长度
const SLIDER_LENGTH: f32 = 96.0;

/// 弹幕设置里横向滑条的长度
const DANMAKU_SLIDER_LENGTH: f32 = 150.0;

/// 弹幕设置左右的留白, 和列表项的文字对齐
const DANMAKU_PADDING: f32 = 10.0;

/// 鼠标从按钮移到面板上要经过一条缝, 等这么久再关闭
const LEAVE_DELAY: Duration = Duration::from_millis(120);

/// 面板的种类
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 音量滑条
    Volume,

    /// 弹幕的行数和字号
    Danmaku,

    /// 清晰度列表
    Quality,
}

/// 当前打开的面板, 整个窗口最多一个
#[derive(Default)]
pub(super) struct Flyout {
    /// 打开的面板和它所属的窗格
    open: Option<(LiveId, Kind)>,

    /// 鼠标是否在面板上
    is_hovered: bool,
}

impl Flyout {
    /// 是否有面板开着
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// 立即关闭面板
    pub(super) fn close(&mut self) {
        *self = Self::default();
    }

    /// 鼠标移到按钮上时打开面板, 离开并且没有移到面板上时关闭
    fn set_anchor_hovered(&mut self, live_id: LiveId, kind: Kind, is_inside: bool) {
        if is_inside {
            self.open = Some((live_id, kind));
            self.is_hovered = false;
        } else if self.open == Some((live_id, kind)) && !self.is_hovered {
            self.open = None;
        }
    }

    /// 鼠标离开面板时关闭
    fn set_hovered(&mut self, is_inside: bool) {
        self.is_hovered = is_inside;
        if !is_inside {
            self.open = None;
        }
    }
}

/// 让按钮悬停时打开面板
///
/// 会设置元素的 `key`
pub(super) fn anchor(button: El, live_id: LiveId, kind: Kind) -> El {
    button
        .key(anchor_key(live_id, kind))
        .hover_delays(Duration::ZERO, LEAVE_DELAY)
        .on_hover_change(move |window: &mut MainWindow, is_inside, _| {
            window.flyout.set_anchor_hovered(live_id, kind, is_inside);
        })
}

/// 生成当前打开的面板
///
/// `popout` 是要生成的独立窗口里的直播, 主窗口为空; 面板只出现在它的按钮所在的窗口
pub(super) fn view(window: &MainWindow, popout: Option<LiveId>) -> Option<El> {
    let (live_id, kind) = window.flyout.open?;
    if window.is_popped(live_id).then_some(live_id) != popout {
        return None;
    }

    let live = window.live(live_id)?;
    let content = match kind {
        Kind::Volume => volume(live_id, live),
        Kind::Danmaku => danmaku(window, live_id, live.danmaku.settings()),
        Kind::Quality => quality(live_id, live),
    };

    Some(
        surface(content, Side::Top, Align::Center)
            .key(format!("flyout/{live_id:?}/{kind:?}"))
            .anchored_fit(anchor_key(live_id, kind), Side::Top, Align::Center, GAP)
            .hover_group_shared(pane::hover_group(live_id))
            .hit()
            .hover_delays(Duration::ZERO, LEAVE_DELAY)
            .on_hover_change(|window: &mut MainWindow, is_inside, _| {
                window.flyout.set_hovered(is_inside);
            }),
    )
}

/// 面板对齐的按钮的标识
fn anchor_key(live_id: LiveId, kind: Kind) -> String {
    format!("control/{live_id:?}/{kind:?}")
}

/// 音量滑条
fn volume(live_id: LiveId, live: &Live) -> El {
    let value = f32::from(live.volume());
    let slider = Slider::new("flyout/volume", "音量", value)
        .length(SLIDER_LENGTH)
        .vertical()
        .build(move |window: &mut MainWindow, value| {
            window.with_live(live_id, |live, _| live.set_volume(rounded(value)));
        });

    labelled_slider(value, slider)
}

/// 行数和字号的横向滑条, 下面是用于全部窗格的按钮
///
/// 只有一个直播时没有别的窗格可用, 按钮不可点
fn danmaku(window: &MainWindow, live_id: LiveId, settings: DanmakuSettings) -> El {
    let rows = Slider::new("flyout/rows", "弹幕行数", f32::from(settings.rows))
        .range(f32::from(*DANMAKU_ROWS.start())..=f32::from(*DANMAKU_ROWS.end()))
        .length(DANMAKU_SLIDER_LENGTH)
        .build(move |window: &mut MainWindow, value| {
            change_danmaku(window, live_id, |settings| settings.rows = rounded(value));
        });
    let font_size = Slider::new("flyout/font-size", "弹幕字号", settings.font_size)
        .range(DANMAKU_FONT_SIZE)
        .length(DANMAKU_SLIDER_LENGTH)
        .build(move |window: &mut MainWindow, value| {
            change_danmaku(window, live_id, |settings| settings.font_size = value);
        });

    let apply = block_button("flyout/apply-to-all", "用于全部窗格", ButtonKind::Secondary)
        .mt(4.0)
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| {
            apply_danmaku_to_all(window, live_id, tx);
        });
    let has_others = window.panes.contents().nth(1).is_some();
    let rows = setting_slider("行数", settings.rows.to_string(), rows);
    let font_size = setting_slider("字号", format!("{:.0}", settings.font_size), font_size);

    col()
        .child(rows.px(DANMAKU_PADDING))
        .child(font_size.px(DANMAKU_PADDING))
        .child(disabled(apply, !has_others))
}

/// 修改一个窗格的弹幕设置
pub(super) fn change_danmaku(
    window: &mut MainWindow,
    live_id: LiveId,
    change: impl FnOnce(&mut DanmakuSettings),
) {
    window.with_live(live_id, |live, _| {
        let mut settings = live.danmaku.settings();
        change(&mut settings);
        live.danmaku.set_settings(settings);
    });
}

/// 把行数和字号用到所有窗格, 不改变各自的开关
///
/// 别的窗格的弹幕可能正好没有变化, 所以用提示告诉用户已经用上了
fn apply_danmaku_to_all(window: &mut MainWindow, live_id: LiveId, tx: &mut Tx) {
    let Some(source) = window.live(live_id).map(|live| live.danmaku.settings()) else {
        return;
    };

    let mut count = 0;
    for live in window.panes.contents_mut() {
        count += 1;
        let is_visible = live.danmaku.settings().is_visible;
        live.danmaku.set_settings(DanmakuSettings {
            is_visible,
            ..source
        });
    }

    window.show_notice(format!("弹幕设置已用于 {count} 个窗格"), tx);
}

/// 清晰度列表, 第一项是自动
fn quality(live_id: LiveId, live: &Live) -> El {
    let automatic = quality_item(live_id, None, "自动", live.chosen_quality().is_none());
    let options = live.quality_options().iter().map(|option| {
        let is_chosen = live.chosen_quality() == Some(option.quality);
        quality_item(live_id, Some(option.quality), &option.name, is_chosen)
    });

    menu_panel("清晰度", std::iter::once(automatic).chain(options)).min_w(112.0)
}

/// 一种清晰度, `None` 表示自动
fn quality_item(live_id: LiveId, quality: Option<Quality>, name: &str, is_chosen: bool) -> El {
    let item = list_item(format!("flyout/quality/{quality:?}"), name)
        .role("menuitem")
        .justify_center()
        .on_press(move |window: &mut MainWindow| {
            window.with_live(live_id, |live, services| {
                live.choose_quality(quality, services);
            });
            window.flyout.close();
        })
        .child(
            text(name)
                .font(theme::TEXT)
                .color(theme::FOREGROUND)
                .nowrap(),
        );

    selected(item, is_chosen)
}

/// 竖向滑条, 数字在上面
fn labelled_slider(value: f32, slider: El) -> El {
    col()
        .items_center()
        .gap(6.0)
        .min_w(28.0)
        .py(4.0)
        .child(
            text(format!("{value:.0}"))
                .font(theme::TEXT_SMALL)
                .color(theme::FOREGROUND),
        )
        .child(slider)
}

/// 滑条的数值取整
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "滑条的范围都在 0..=100 以内"
)]
pub(super) fn rounded(value: f32) -> u8 {
    value.round() as u8
}
