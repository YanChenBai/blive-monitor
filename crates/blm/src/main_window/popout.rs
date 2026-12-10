//! 独立窗口: 把窗格里的直播放到单独的无边框窗口里播放
//!
//! 直播仍然属于原来的窗格, 窗格里显示占位; 关掉独立窗口, 直播就回到窗格里显示

use blm_layout::PaneId;
use blm_ui::{capsule, icon_button, icons, selected, theme};
use rune::{Color, Cx, El, SharedWindowSpec, Titlebar, Tx, WindowHandle, el};

use super::{MainWindow, TITLEBAR_HEIGHT, flyout, overlay_view, pane};
use crate::live::LiveId;

/// 独立窗口标识的前缀, 后面是直播的标识
const KEY_PREFIX: &str = "popout/";

/// 刚打开时的大小, 16:9
const SIZE: (f32, f32) = (640.0, 360.0);

/// 最小的大小, 再小控制条放不下
const MIN_SIZE: (f32, f32) = (360.0, 240.0);

/// 右上角胶囊和窗口边缘的距离
const MARGIN: f32 = 8.0;

/// 右上角胶囊里按钮的数量: 置顶, 最小化, 最大化, 放回窗格
const BUTTONS: f32 = 4.0;

/// 一个打开着的独立窗口
pub(super) struct Popout {
    /// 窗口里播放的直播
    live: LiveId,

    /// 用来关闭窗口和设置置顶
    handle: WindowHandle,

    /// 窗口是否置顶
    is_on_top: bool,
}

impl MainWindow {
    /// 直播是否正在独立窗口里播放
    pub(super) fn is_popped(&self, live: LiveId) -> bool {
        self.popouts.iter().any(|popout| popout.live == live)
    }

    /// 窗格里的直播在独立窗口里播放时, 返回直播的标识
    pub(super) fn popout_of(&self, pane: PaneId) -> Option<LiveId> {
        let live = self.panes.get(pane)?.id;

        self.is_popped(live).then_some(live)
    }

    /// 把窗格里的直播放到独立窗口里; 已经在独立窗口里时把窗口拿到前面
    pub(super) fn pop_out(&mut self, pane: PaneId, tx: &mut Tx) {
        let Some(live) = self.panes.get(pane) else {
            return;
        };
        let id = live.id;
        if self.is_popped(id) {
            tx.focus_window(window_key(id));
            return;
        }

        let title = live
            .room
            .as_ref()
            .map_or_else(|| "直播".to_owned(), |room| room.name.clone());
        let spec = SharedWindowSpec::new(window_key(id), title, SIZE, view)
            .min_size(MIN_SIZE)
            .titlebar(Titlebar::new(TITLEBAR_HEIGHT).controls(false))
            // 主窗口最小化时可能不再轮询, 独立窗口自己也要处理消息和隐藏控件
            .poll(MainWindow::poll)
            .on_open_failed(MainWindow::popout_failed)
            .on_close(MainWindow::popout_closed);
        let handle = tx.open_shared_window(spec);

        // 独占时其他窗格看不见, 占位留在那里没有意义
        if self.panes.solo() == Some(pane) {
            self.panes.toggle_solo(pane);
        }
        self.popouts.push(Popout {
            live: id,
            handle,
            is_on_top: false,
        });
    }

    /// 关掉独立窗口, 直播回到窗格里
    pub(super) fn bring_back(&mut self, live: LiveId) {
        let Some(index) = self.popouts.iter().position(|popout| popout.live == live) else {
            return;
        };

        // 关闭后还会调用 `popout_closed`, 那时已经找不到, 什么也不做
        self.popouts.remove(index).handle.close();
    }

    /// 直播已经不在任何窗格里时, 关掉它的独立窗口
    ///
    /// 移出窗格, 换了别的直播, 或者换布局时放不下, 都会走到这里
    pub(super) fn close_orphan_popouts(&mut self) {
        let (kept, orphaned): (Vec<_>, Vec<_>) = std::mem::take(&mut self.popouts)
            .into_iter()
            .partition(|popout| self.panes.find(|live| live.id == popout.live).is_some());
        self.popouts = kept;

        for popout in orphaned {
            popout.handle.close();
        }
    }

    /// 窗口被关掉了, 包括按 Alt+F4 和打开失败
    fn popout_closed(&mut self, tx: &mut Tx) {
        if let Some(live) = tx.window_key().and_then(live_of) {
            self.popouts.retain(|popout| popout.live != live);
        }
    }

    /// 打开失败时直播留在窗格里, 之后会调用 `popout_closed`
    fn popout_failed(&mut self, error: &str, tx: &mut Tx) {
        tracing::warn!("打开独立窗口失败：{error}");
        self.show_notice("打开独立窗口失败".to_owned(), tx);
    }

    /// 置顶独立窗口, 或者取消置顶
    fn toggle_popout_on_top(&mut self, live: LiveId) {
        let Some(popout) = self.popouts.iter_mut().find(|popout| popout.live == live) else {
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

    let root = el().key("popout").w_full().h_full().fill(Color::BLACK);
    let Some(live_id) = cx.window_key().and_then(live_of) else {
        return root;
    };
    // 直播刚被移走时窗口还没来得及关, 先画黑色
    let Some(pane) = window.panes.find(|live| live.id == live_id) else {
        return root;
    };
    let Some(live) = window.panes.get(pane) else {
        return root;
    };

    let (width, _) = cx.window_size();
    let reserved = (0.0, buttons_width() + MARGIN);
    let titlebar = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR_HEIGHT)
        .window_drag();
    let content = pane::live_layers(window, pane, live, width, reserved)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .on_double_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized())
        .child(titlebar)
        .child(buttons(window, live_id, cx.is_maximized()));

    root.child(content)
        .children(flyout::view(window, Some(live_id)))
        .children(overlay_view(window, Some(live_id)))
}

/// 右上角的窗口按钮, 鼠标在画面上时显示
fn buttons(window: &MainWindow, live: LiveId, is_maximized: bool) -> El {
    let is_on_top = window
        .popouts
        .iter()
        .any(|popout| popout.live == live && popout.is_on_top);
    let pin_label = if is_on_top { "取消置顶" } else { "置顶" };
    let pin = icon_button("popout/pin", &icons::PIN, pin_label)
        .on_press(move |window: &mut MainWindow| window.toggle_popout_on_top(live));
    let minimize = icon_button("popout/minimize", &icons::MINIMIZE, "最小化")
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.minimize());
    let maximize = if is_maximized { "还原" } else { "最大化" };
    let maximize = icon_button("popout/maximize", &icons::MAXIMIZE, maximize)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized());
    let back = icon_button("popout/back", &icons::CLOSE, "关闭并放回窗格")
        .hover_fill(theme::CLOSE)
        .on_press(move |window: &mut MainWindow| window.bring_back(live));
    let shown = if window.auto_hide.is_hidden() {
        0.0
    } else {
        1.0
    };

    capsule(
        "popout/buttons",
        [selected(pin, is_on_top), minimize, maximize, back],
    )
    .pin(Some(MARGIN), None, Some(MARGIN), None)
    .group_opacity(0.0, shown)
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
}
