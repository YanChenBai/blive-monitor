use std::time::Duration;

use blm_ui::{icon_button, icons, theme};
use rune::{Anim, Cursor, El, Icon, PointerEvent, Transition, Tx, col, icon, row, spacer};

use super::search::Purpose;
use super::{MainWindow, controls, rearrange};

/// 功能栏的宽度
pub(super) const WIDTH: f32 = 56.0;

/// 功能栏里按钮的边长
const BUTTON: f32 = 40.0;

/// 鼠标移出后等这么久才收起
const LEAVE_DELAY: Duration = Duration::from_millis(300);

/// 箭头的宽高
const ARROW: (f32, f32) = (20.0, 52.0);

/// 箭头图标的边长
const ARROW_ICON: f32 = 14.0;

/// 箭头背景的不透明度
const ARROW_OPACITY: f32 = 0.9;

/// 鼠标离左边缘这么近时箭头开始露出
const REVEAL_START: f32 = 96.0;

/// 鼠标离左边缘这么近时箭头完全露出
const REVEAL_END: f32 = 24.0;

/// 箭头中心和窗口上下边缘至少保留的距离
const ARROW_MARGIN: f32 = 34.0;

/// 左侧功能栏的状态
#[derive(Default)]
pub(super) struct Rail {
    /// 是否展开浮在画面上, 固定显示时不使用
    is_open: bool,

    /// 到这个时间收起, 鼠标在功能栏上时为空
    closes_at: Option<f64>,

    /// 左边缘的箭头, 鼠标离得远时为空
    arrow: Option<Arrow>,
}

/// 从左边缘探出的箭头
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arrow {
    /// 露出的比例, 从 0 到 1
    reveal: f32,

    /// 中心的纵向位置
    y: f32,
}

impl Rail {
    /// 收起功能栏和箭头
    pub(super) fn close(&mut self) {
        *self = Self::default();
    }

    /// 鼠标离开窗口时收回箭头
    pub(super) fn hide_arrow(&mut self) {
        self.arrow = None;
    }

    /// 到时间时收起, 收起了返回 `true`
    pub(super) fn poll(&mut self, seconds: f64, tx: &mut Tx) -> bool {
        if self.closes_at.is_none_or(|closes_at| seconds < closes_at) {
            return false;
        }

        self.close();
        // 不是由操作直接引起的改变默认没有动画
        tx.animated();

        true
    }

    /// 展开功能栏, 代替箭头
    fn open(&mut self) {
        *self = Self {
            is_open: true,
            ..Self::default()
        };
    }

    /// 稍后收起, 已经在等待时不重新计时
    fn close_later(&mut self, tx: &mut Tx) {
        if !self.is_open || self.closes_at.is_some() {
            return;
        }

        let closes_at = tx.clock() + LEAVE_DELAY.as_secs_f64();
        self.closes_at = Some(closes_at);
        tx.wake_at(closes_at);
    }
}

impl MainWindow {
    /// 功能栏是否固定显示, 这时窗格让出它的位置
    pub(super) fn is_rail_pinned(&self) -> bool {
        self.panes.is_empty()
    }

    /// 功能栏是否盖住了左边的窗格
    pub(super) fn is_rail_floating(&self) -> bool {
        self.rail.is_open && !self.is_rail_pinned()
    }

    /// 鼠标在窗格页上移动时更新箭头, 功能栏展开时准备收起
    pub(super) fn track_pointer(&mut self, event: PointerEvent, tx: &mut Tx) {
        // 功能栏滑出来之前鼠标就移走时, 它不会收到离开的通知, 所以在这里也要处理
        self.rail.close_later(tx);

        let arrow = self.arrow_at(event.window_x, event.window_y, event.pressing);
        if arrow == self.rail.arrow {
            // 大多数移动都离边缘很远, 不需要重新生成界面
            tx.live_only();
            return;
        }

        self.rail.arrow = arrow;
    }

    /// 鼠标在这个位置时的箭头
    ///
    /// 按住鼠标, 打开弹层, 或者在窗格的控制条上时没有
    fn arrow_at(&self, x: f32, y: f32, is_pressing: bool) -> Option<Arrow> {
        let is_busy = is_pressing || self.overlay.is_some() || self.gesture.is_some();
        let has_rail = self.is_rail_pinned() || self.rail.is_open;
        if is_busy || has_rail || x >= REVEAL_START || self.is_on_controls(x, y) {
            return None;
        }

        let reveal = (REVEAL_START - x) / (REVEAL_START - REVEAL_END);
        let lowest = (self.size.1 - ARROW_MARGIN).max(ARROW_MARGIN);

        Some(Arrow {
            reveal: reveal.clamp(0.0, 1.0),
            y: y.clamp(ARROW_MARGIN, lowest),
        })
    }

    /// 这个位置是不是某个直播的控制条
    fn is_on_controls(&self, x: f32, y: f32) -> bool {
        if self.panes.solo().is_some() {
            return y >= self.size.1 - controls::HEIGHT;
        }

        let point = self.page_point([x, y]);
        let Some((pane, rect)) = rearrange::pane_at(self.panes.layout(), point) else {
            return false;
        };
        let bottom = (rect.y + rect.height) * self.size.1;

        self.panes.get(pane).is_some() && y >= bottom - controls::HEIGHT
    }
}

/// 生成功能栏, 收起时返回 `None`
pub(super) fn view(window: &MainWindow) -> Option<El> {
    if !window.is_rail_pinned() && !window.rail.is_open {
        return None;
    }

    let search = button("rail/search", &icons::SEARCH, "搜索 (Ctrl+K)")
        .on_press(|window: &mut MainWindow| window.open_search(Purpose::Add(None)));
    let mixer = button("rail/mixer", &icons::MIXER, "调音台").on_press(MainWindow::open_mixer);

    Some(
        col()
            .key("rail")
            .role("toolbar")
            .label("功能栏")
            .pin(Some(0.0), Some(0.0), None, Some(0.0))
            .w(WIDTH)
            .items_center()
            .py(8.0)
            .gap(4.0)
            .fill(theme::BACKGROUND)
            .border_sides([0.0, 1.0, 0.0, 0.0], theme::BORDER)
            .transition(Transition::offset(-WIDTH, 0.0))
            .transition_motion(theme::ENTER, theme::EXIT)
            .window_drag()
            .on_hover_change(|window: &mut MainWindow, is_inside, tx| {
                if is_inside {
                    window.rail.closes_at = None;
                } else {
                    window.rail.close_later(tx);
                }
            })
            .children([search, spacer(), mixer]),
    )
}

/// 功能栏里的图标按钮
fn button(key: &str, glyph: &'static Icon, label: &str) -> El {
    icon_button(key, glyph, label).size(BUTTON, BUTTON)
}

/// 生成左边缘的箭头, 鼠标离得远时返回 `None`
pub(super) fn arrow_view(window: &MainWindow) -> Option<El> {
    let arrow = window.rail.arrow?;
    let (width, height) = ARROW;

    Some(
        row()
            .key("rail-arrow")
            .role("button")
            .label("展开功能栏")
            .focusable(true)
            .press_on_return()
            .absolute((arrow.reveal - 1.0) * width, arrow.y - height / 2.0)
            .size(width, height)
            // 直接跟着鼠标, 不做动画
            .frame_motion(Anim::INSTANT)
            .center()
            .corners([0.0, theme::RADIUS_MODAL, theme::RADIUS_MODAL, 0.0])
            .fill(theme::BACKGROUND.alpha(ARROW_OPACITY))
            .border(1.0, theme::BORDER)
            .hover_fill(theme::HIGHLIGHT)
            .hover_motion(theme::HOVER, theme::HOVER)
            .cursor(Cursor::Pointer)
            .transition(Transition::opacity())
            .transition_motion(theme::HOVER, theme::HOVER)
            .on_press(|window: &mut MainWindow| window.rail.open())
            .child(icon(&icons::CHEVRON_RIGHT, ARROW_ICON).color(theme::FOREGROUND)),
    )
}
