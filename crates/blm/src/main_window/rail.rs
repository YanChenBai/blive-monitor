use std::time::Duration;

use blm_ui::{icon_button, icons, pressable, theme};
use rune::{Anim, Cursor, El, Icon, PointerEvent, Transition, Tx, col, icon, row, spacer};

use super::search::Purpose;
use super::{MainWindow, controls, rearrange};

/// 功能栏的宽度
pub(super) const WIDTH: f32 = 56.0;

/// 功能栏里按钮的边长
const BUTTON: f32 = 40.0;

/// 功能栏里账号头像的大小
const AVATAR: f32 = 26.0;

/// 鼠标移出后等这么久才收起
const LEAVE_DELAY: Duration = Duration::from_millis(300);

/// 箭头的宽高, 右边是半个椭圆
const ARROW: (f32, f32) = (24.0, 72.0);

/// 箭头图标的边长
const ARROW_ICON: f32 = 18.0;

/// 箭头背景的不透明度, 透出后面的画面
///
/// 用深灰而不是黑色, 画面两侧是黑边时也看得见
const ARROW_OPACITY: f32 = 0.7;

/// 悬停时箭头背景的不透明度
const ARROW_HOVER_OPACITY: f32 = 0.95;

/// 鼠标离左边缘这么近时弹出箭头
const REACH: f32 = 48.0;

/// 箭头中心和窗口上下边缘至少保留的距离
const ARROW_MARGIN: f32 = 34.0;

/// 左侧功能栏的状态
#[derive(Default)]
pub(super) struct Rail {
    /// 是否展开浮在画面上, 固定显示时不使用
    is_open: bool,

    /// 到这个时间收起, 鼠标在功能栏的宽度以内时为空
    closes_at: Option<f64>,

    /// 左边缘箭头中心的纵向位置, 鼠标离得远时为空
    arrow: Option<f32>,
}

impl Rail {
    /// 收起功能栏和箭头
    pub(super) fn close(&mut self) {
        *self = Self::default();
    }

    /// 鼠标离开窗口时收回箭头, 展开的功能栏稍后收起
    pub(super) fn leave_window(&mut self, tx: &mut Tx) {
        self.arrow = None;
        self.close_later(tx);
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

    /// 鼠标在窗格页上移动时更新箭头, 移出功能栏的宽度后准备收起
    pub(super) fn track_pointer(&mut self, event: PointerEvent, tx: &mut Tx) {
        // 按位置判断而不用功能栏自己的离开通知: 它滑出来的过程中,
        // 鼠标没动也会先收到在上面, 再收到不在上面
        if event.window_x < WIDTH {
            self.rail.closes_at = None;
        } else {
            self.rail.close_later(tx);
        }

        // 按住箭头时手抖一下, 不能把它收起, 否则这次点击就丢了
        let is_pressing_arrow = event.pressing && event.window_x < ARROW.0;
        if is_pressing_arrow && self.rail.arrow.is_some() {
            tx.live_only();
            return;
        }

        let arrow = self.arrow_at(event.window_x, event.window_y, event.pressing);
        if arrow == self.rail.arrow {
            // 大多数移动都离边缘很远, 不需要重新生成界面
            tx.live_only();
            return;
        }

        self.rail.arrow = arrow;
    }

    /// 鼠标在这个位置时箭头中心的纵向位置
    ///
    /// 按住鼠标, 打开弹层, 或者在窗格的控制条上时没有箭头
    fn arrow_at(&self, x: f32, y: f32, is_pressing: bool) -> Option<f32> {
        let is_busy = is_pressing || self.overlay.is_some() || self.gesture.is_some();
        let has_rail = self.is_rail_pinned() || self.rail.is_open;
        if is_busy || has_rail || x >= REACH || self.is_on_controls(x, y) {
            return None;
        }

        let lowest = (self.size.1 - ARROW_MARGIN).max(ARROW_MARGIN);

        Some(y.clamp(ARROW_MARGIN, lowest))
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
    let account = account_button(window).on_press(MainWindow::open_accounts);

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
            // 只用进入的通知, 离开由窗格页按位置判断
            .on_hover_change(|window: &mut MainWindow, is_inside, _| {
                if is_inside {
                    window.rail.closes_at = None;
                }
            })
            .children([search, spacer(), mixer, account]),
    )
}

/// 功能栏里的图标按钮
fn button(key: &str, glyph: &'static Icon, label: &str) -> El {
    icon_button(key, glyph, label).size(BUTTON, BUTTON)
}

/// 默认账号的头像, 没有登录时是人形图标
fn account_button(window: &MainWindow) -> El {
    let Some(account) = window.accounts.default_account() else {
        return button("rail/account", &icons::USER, "登录");
    };

    pressable(row(), "rail/account", "账号")
        .size(BUTTON, BUTTON)
        .hover_fill(theme::VIDEO_HIGHLIGHT)
        .help(account.name.as_str())
        .child(window.picture(&account.name, &account.avatar_url, AVATAR))
}

/// 生成左边缘的箭头, 鼠标离得远时返回 `None`
pub(super) fn arrow_view(window: &MainWindow) -> Option<El> {
    let y = window.rail.arrow?;
    let (width, height) = ARROW;

    Some(
        row()
            .key("rail-arrow")
            .role("button")
            .label("展开功能栏")
            .focusable(true)
            .press_on_return()
            .absolute(0.0, y - height / 2.0)
            .size(width, height)
            // 上下直接跟着鼠标, 只有出现和消失时滑动
            .frame_motion(Anim::INSTANT)
            .center()
            .corners([0.0, width, width, 0.0])
            .fill(theme::HIGHLIGHT.alpha(ARROW_OPACITY))
            .hover_fill(theme::HIGHLIGHT.alpha(ARROW_HOVER_OPACITY))
            .hover_motion(theme::HOVER, theme::HOVER)
            .cursor(Cursor::Pointer)
            .transition(Transition::offset(-width, 0.0))
            .transition_motion(theme::HOVER, theme::HOVER)
            .on_press(|window: &mut MainWindow| window.rail.open())
            .child(icon(&icons::CHEVRON_RIGHT, ARROW_ICON).color(theme::FOREGROUND)),
    )
}
