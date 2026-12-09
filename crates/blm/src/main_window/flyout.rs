use std::time::Duration;

use blm_api::Quality;
use blm_layout::PaneId;
use blm_ui::{ButtonKind, Slider, button, menu_panel, selected, surface, theme};
use rune::{Align, Cursor, El, Side, col, row, text};

use super::{MainWindow, pane};
use crate::live::{DANMAKU_FONT_SIZE, DANMAKU_ROWS, DanmakuSettings, Live};

/// 面板和按钮之间的距离
const GAP: f32 = 4.0;

/// 竖向滑条的长度
const SLIDER_LENGTH: f32 = 96.0;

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
    open: Option<(PaneId, Kind)>,

    /// 鼠标是否在面板上
    is_hovered: bool,
}

impl Flyout {
    /// 立即关闭面板
    pub(super) fn close(&mut self) {
        *self = Self::default();
    }

    /// 鼠标移到按钮上时打开面板, 离开并且没有移到面板上时关闭
    fn set_anchor_hovered(&mut self, pane: PaneId, kind: Kind, is_inside: bool) {
        if is_inside {
            self.open = Some((pane, kind));
            self.is_hovered = false;
        } else if self.open == Some((pane, kind)) && !self.is_hovered {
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
pub(super) fn anchor(button: El, pane: PaneId, kind: Kind) -> El {
    button
        .key(anchor_key(pane, kind))
        .hover_delays(Duration::ZERO, LEAVE_DELAY)
        .on_hover_change(move |window: &mut MainWindow, is_inside, _| {
            window.flyout.set_anchor_hovered(pane, kind, is_inside);
        })
}

/// 生成当前打开的面板
pub(super) fn view(window: &MainWindow) -> Option<El> {
    let (pane, kind) = window.flyout.open?;
    let live = window.panes.get(pane)?;
    let content = match kind {
        Kind::Volume => volume(pane, live),
        Kind::Danmaku => danmaku(pane, live.danmaku.settings()),
        Kind::Quality => quality(pane, live),
    };

    Some(
        surface(content)
            .key(format!("flyout/{pane:?}/{kind:?}"))
            .anchored_fit(anchor_key(pane, kind), Side::Top, Align::Center, GAP)
            .hover_group_shared(pane::hover_group(pane))
            .hit()
            .hover_delays(Duration::ZERO, LEAVE_DELAY)
            .on_hover_change(|window: &mut MainWindow, is_inside, _| {
                window.flyout.set_hovered(is_inside);
            }),
    )
}

/// 面板对齐的按钮的标识
fn anchor_key(pane: PaneId, kind: Kind) -> String {
    format!("control/{pane:?}/{kind:?}")
}

/// 音量滑条
fn volume(pane: PaneId, live: &Live) -> El {
    let value = f32::from(live.volume());
    let slider = Slider::new("flyout/volume", "音量", value)
        .length(SLIDER_LENGTH)
        .vertical()
        .build(move |window: &mut MainWindow, value| {
            window.with_live(pane, |live, _| live.set_volume(rounded(value)));
        });

    labelled_slider(None, value, slider)
}

/// 行数和字号的滑条, 以及用于全部窗格的按钮
fn danmaku(pane: PaneId, settings: DanmakuSettings) -> El {
    let rows = Slider::new("flyout/rows", "弹幕行数", f32::from(settings.rows))
        .range(f32::from(*DANMAKU_ROWS.start())..=f32::from(*DANMAKU_ROWS.end()))
        .length(SLIDER_LENGTH)
        .vertical()
        .build(move |window: &mut MainWindow, value| {
            change_danmaku(window, pane, |settings| settings.rows = rounded(value));
        });
    let font_size = Slider::new("flyout/font-size", "弹幕字号", settings.font_size)
        .range(DANMAKU_FONT_SIZE)
        .length(SLIDER_LENGTH)
        .vertical()
        .build(move |window: &mut MainWindow, value| {
            change_danmaku(window, pane, |settings| settings.font_size = value);
        });
    let apply_to_all = button("flyout/apply-to-all", "用于全部窗格", ButtonKind::Secondary)
        .on_press(move |window: &mut MainWindow| apply_danmaku_to_all(window, pane));

    col()
        .items_center()
        .gap(8.0)
        .padding(4.0)
        .child(
            row()
                .gap(24.0)
                .child(labelled_slider(
                    Some("行数"),
                    f32::from(settings.rows),
                    rows,
                ))
                .child(labelled_slider(Some("字号"), settings.font_size, font_size)),
        )
        .child(apply_to_all)
}

/// 修改一个窗格的弹幕设置
pub(super) fn change_danmaku(
    window: &mut MainWindow,
    pane: PaneId,
    change: impl FnOnce(&mut DanmakuSettings),
) {
    window.with_live(pane, |live, _| {
        let mut settings = live.danmaku.settings();
        change(&mut settings);
        live.danmaku.set_settings(settings);
    });
}

/// 把行数和字号用到所有窗格, 不改变各自的开关
fn apply_danmaku_to_all(window: &mut MainWindow, pane: PaneId) {
    let Some(source) = window.panes.get(pane).map(|live| live.danmaku.settings()) else {
        return;
    };

    for live in window.panes.contents_mut() {
        let is_visible = live.danmaku.settings().is_visible;
        live.danmaku.set_settings(DanmakuSettings {
            is_visible,
            ..source
        });
    }
}

/// 清晰度列表, 第一项是自动
fn quality(pane: PaneId, live: &Live) -> El {
    let automatic = quality_item(pane, None, "自动", live.chosen_quality().is_none());
    let options = live.quality_options().iter().map(|option| {
        let is_chosen = live.chosen_quality() == Some(option.quality);
        quality_item(pane, Some(option.quality), &option.name, is_chosen)
    });

    menu_panel("清晰度", std::iter::once(automatic).chain(options)).min_w(96.0)
}

/// 一种清晰度, `None` 表示自动
fn quality_item(pane: PaneId, quality: Option<Quality>, name: &str, is_chosen: bool) -> El {
    let item = row()
        .key(format!("flyout/quality/{quality:?}"))
        .role("menuitem")
        .label(name)
        .focusable(true)
        .press_on_return()
        .center()
        .w_full()
        .h(30.0)
        .px(10.0)
        .radius(theme::RADIUS)
        .cursor(Cursor::Pointer)
        .hover_fill(theme::HIGHLIGHT)
        .hover_motion(theme::HOVER, theme::HOVER)
        .on_press(move |window: &mut MainWindow| {
            window.with_live(pane, |live, services| {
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

/// 竖向滑条, 数字在上面, 名字在下面
fn labelled_slider(label: Option<&str>, value: f32, slider: El) -> El {
    let label = label.map(|label| text(label).font(theme::TEXT_SMALL).color(theme::MUTED));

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
        .children(label)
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
