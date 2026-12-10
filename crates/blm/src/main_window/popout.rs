//! 独立窗口: 把直播从窗格里拿出来, 放到单独的无边框窗口里播放
//!
//! 直播离开窗格, 窗格空出来可以放别的; 有空窗格时可以放回去, 关掉窗口就停止播放

use blm_layout::PaneId;
use blm_ui::{capsule, disabled, icon_button, icons, selected, theme};
use rune::{Color, Cx, El, SharedWindowSpec, Titlebar, Tx, WindowHandle, el};

use super::{MainWindow, TITLEBAR_HEIGHT, controls, flyout, overlay_view, pane};
use crate::live::{Live, LiveId};

/// 独立窗口标识的前缀, 后面是直播的标识
const KEY_PREFIX: &str = "popout/";

/// 刚打开时的大小, 16:9
const SIZE: (f32, f32) = (640.0, 360.0);

/// 最小的大小, 再小控制条放不下
const MIN_SIZE: (f32, f32) = (360.0, 240.0);

/// 右上角胶囊和窗口边缘的距离
const MARGIN: f32 = 8.0;

/// 右上角胶囊里按钮的数量: 置顶, 放回窗格, 最小化, 最大化, 关闭
const BUTTONS: f32 = 5.0;

/// 一个打开着的独立窗口
pub(super) struct Popout {
    /// 窗口里播放的直播, 不在任何窗格里
    pub(super) live: Live,

    /// 用来关闭窗口和设置置顶
    handle: WindowHandle,

    /// 窗口是否置顶
    is_on_top: bool,
}

impl MainWindow {
    /// 直播是否在独立窗口里播放
    pub(super) fn is_popped(&self, live: LiveId) -> bool {
        self.popouts.iter().any(|popout| popout.live.id == live)
    }

    /// 把窗格里的直播拿出来, 放到独立窗口里, 窗格变空
    pub(super) fn pop_out(&mut self, pane: PaneId, tx: &mut Tx) {
        let Some(live) = self.panes.take(pane) else {
            return;
        };

        let title = live
            .room
            .as_ref()
            .map_or_else(|| "直播".to_owned(), |room| room.name.clone());
        let spec = SharedWindowSpec::new(window_key(live.id), title, SIZE, view)
            .min_size(MIN_SIZE)
            .titlebar(Titlebar::new(TITLEBAR_HEIGHT).controls(false))
            .on_open_failed(MainWindow::popout_failed)
            .on_close(MainWindow::popout_closed);
        let handle = tx.open_shared_window(spec);

        // 独占的窗格空了, 独占没有意义
        if self.panes.solo() == Some(pane) {
            self.panes.leave_solo();
        }
        self.popouts.push(Popout {
            live,
            handle,
            is_on_top: false,
        });
    }

    /// 有空窗格时可以放回去
    pub(super) fn can_bring_back(&self) -> bool {
        self.panes.first_vacant().is_some()
    }

    /// 把直播放回第一个空窗格, 然后关掉独立窗口; 没有空窗格时什么也不做
    pub(super) fn bring_back(&mut self, live: LiveId) {
        let Some(pane) = self.panes.first_vacant() else {
            return;
        };
        let Some(popout) = self.take_popout(live) else {
            return;
        };

        // 关闭后还会调用 `popout_closed`, 那时已经找不到, 什么也不做
        popout.handle.close();
        self.panes.put(pane, popout.live);
    }

    /// 关掉独立窗口并停止播放
    fn close_popout(&mut self, live: LiveId) {
        if let Some(popout) = self.take_popout(live) {
            popout.handle.close();
        }
    }

    /// 窗口被关掉了, 包括按 Alt+F4 和打开失败; 直播停止播放
    fn popout_closed(&mut self, tx: &mut Tx) {
        if let Some(live) = tx.window_key().and_then(live_of) {
            self.take_popout(live);
        }
    }

    /// 打开失败, 之后会调用 `popout_closed`
    fn popout_failed(&mut self, error: &str, tx: &mut Tx) {
        tracing::warn!("打开独立窗口失败：{error}");
        self.show_notice("打开独立窗口失败", tx);
    }

    /// 从列表里拿走独立窗口, 先记住直播的设置
    fn take_popout(&mut self, live: LiveId) -> Option<Popout> {
        let index = self
            .popouts
            .iter()
            .position(|popout| popout.live.id == live)?;
        self.remember_settings();

        Some(self.popouts.remove(index))
    }

    /// 置顶独立窗口, 或者取消置顶
    fn toggle_popout_on_top(&mut self, live: LiveId) {
        let Some(popout) = self
            .popouts
            .iter_mut()
            .find(|popout| popout.live.id == live)
        else {
            return;
        };

        popout.is_on_top = !popout.is_on_top;
        popout.handle.set_always_on_top(popout.is_on_top);
    }
}

/// 独立窗口的标识, 窗口的回调和界面靠它找到直播
fn window_key(live: LiveId) -> String {
    format!("{KEY_PREFIX}{}", live.0)
}

/// 从窗口的标识里取出直播的标识
fn live_of(key: &str) -> Option<LiveId> {
    key.strip_prefix(KEY_PREFIX)?.parse().ok().map(LiveId)
}

/// 生成独立窗口: 画面和控件和窗格里一样, 右上角是窗口按钮
fn view(window: &MainWindow, cx: &mut Cx<MainWindow>) -> El {
    cx.help_look(theme::help_look());

    let root = controls::reveal_on_move(el().key("popout").w_full().h_full().fill(Color::BLACK));
    // 直播刚被放回或关掉时窗口还没来得及关, 先画黑色
    let Some(popout) = cx
        .window_key()
        .and_then(live_of)
        .and_then(|live| window.popouts.iter().find(|popout| popout.live.id == live))
    else {
        return root;
    };
    let live = &popout.live;

    let (width, _) = cx.window_size();
    let reserved = (0.0, buttons_width() + MARGIN);
    let titlebar = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR_HEIGHT)
        .window_drag();
    let content = pane::live_layers(window, live, width, reserved)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .on_double_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized())
        .child(titlebar)
        .child(buttons(window, popout, cx.is_maximized()));

    root.child(content)
        .children(flyout::view(window, Some(live.id)))
        .children(overlay_view(window, Some(live.id)))
}

/// 右上角的窗口按钮, 鼠标在画面上时显示
fn buttons(window: &MainWindow, popout: &Popout, is_maximized: bool) -> El {
    let live = popout.live.id;

    let pin_label = if popout.is_on_top {
        "取消置顶"
    } else {
        "置顶"
    };
    let pin = icon_button("popout/pin", &icons::PIN, pin_label)
        .on_press(move |window: &mut MainWindow| window.toggle_popout_on_top(live));
    let back_label = if window.can_bring_back() {
        "放回窗格"
    } else {
        "没有空窗格"
    };
    let back = icon_button("popout/back", &icons::PANES, back_label)
        .on_press(move |window: &mut MainWindow| window.bring_back(live));
    let minimize = icon_button("popout/minimize", &icons::MINIMIZE, "最小化")
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.minimize());
    let maximize = if is_maximized { "还原" } else { "最大化" };
    let maximize = icon_button("popout/maximize", &icons::MAXIMIZE, maximize)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized());
    let close = icon_button("popout/close", &icons::CLOSE, "关闭")
        .hover_fill(theme::CLOSE)
        .on_press(move |window: &mut MainWindow| window.close_popout(live));
    let shown = if window.auto_hide.is_hidden() {
        0.0
    } else {
        1.0
    };

    let buttons = [
        selected(pin, popout.is_on_top),
        disabled(back, !window.can_bring_back()),
        minimize,
        maximize,
        close,
    ];
    capsule("popout/buttons", buttons)
        .pin(None, Some(MARGIN), Some(MARGIN), None)
        .group_opacity(controls::rest_opacity(window, live), shown)
        .hover_motion(theme::ENTER, theme::EXIT)
        .opacity_motion(theme::ENTER)
}

/// 右上角胶囊的宽度, 名字要给它让出位置
fn buttons_width() -> f32 {
    BUTTONS * theme::ICON_BUTTON
        + (BUTTONS - 1.0) * theme::CAPSULE_GAP
        + theme::CAPSULE_PADDING * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_key_leads_back_to_the_live() {
        assert_eq!(live_of(&window_key(LiveId(7))), Some(LiveId(7)));
    }

    #[test]
    fn other_window_keys_have_no_live() {
        assert_eq!(live_of("main"), None);
    }

    #[test]
    fn moving_the_pointer_in_a_popout_reveals_hidden_controls() {
        let mut window = MainWindow::new();
        window.auto_hide.poll(1000.0, true);
        let mut runtime = rune::Runtime::new(window, view, SIZE, rune::Env::new(true, 1.0));
        runtime.frame(0.0);

        runtime.pointer_move(100.0, 100.0);
        runtime.frame(0.016);

        assert!(!runtime.state.auto_hide.is_hidden());
    }
}
