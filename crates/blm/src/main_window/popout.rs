//! 独立窗口: 把直播从窗格里拿出来, 放到单独的无边框窗口里播放
//!
//! 直播离开窗格, 窗格空出来可以放别的; 有空窗格时可以放回去, 关掉窗口就停止播放;
//! 把窗格拖出主窗口会打开独立窗口, 把独立窗口的画面拖回窗格上会放回去

use blm_layout::PaneId;
use blm_ui::{capsule, disabled, icon_button, icons, selected, theme};
use rune::{Color, Cx, El, SharedWindowSpec, Titlebar, Tx, WindowHandle, WindowPlacement, el};

use super::{MainWindow, TITLEBAR_HEIGHT, controls, flyout, overlay_view, pane, rearrange};
use crate::live::{Live, LiveId};
use crate::panes::Zone;

mod moving;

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

/// 从独立窗口里拖出来的直播, 放到主窗口的窗格上就放回去
#[derive(Clone, Copy, Debug)]
pub(super) struct Docking(pub(super) LiveId);

/// 一个打开着的独立窗口
pub(super) struct Popout {
    /// 窗口里播放的直播, 不在任何窗格里
    pub(super) live: Live,

    /// 用来关闭窗口和设置置顶
    handle: WindowHandle,

    /// 窗口是否置顶
    is_on_top: bool,

    /// 窗口左上角在桌面上的位置, 逻辑点; 和窗格交换时新窗口开在这里
    position: Option<(f64, f64)>,

    /// 直播原来所在的窗格, 放回时它还空着就放回这里
    origin: PaneId,

    /// 窗口左上角在桌面上的位置, 物理像素; 移动窗口时用
    pixels: Option<(i32, i32)>,

    /// 正在拖标题栏时, 鼠标抓在窗口里的位置, 物理像素
    grab: Option<(i32, i32)>,
}

impl MainWindow {
    /// 直播是否在独立窗口里播放
    pub(super) fn is_popped(&self, live: LiveId) -> bool {
        self.popouts.iter().any(|popout| popout.live.id == live)
    }

    /// 把窗格里的直播拿出来, 放到独立窗口里, 窗格变空
    pub(super) fn pop_out(&mut self, pane: PaneId, tx: &mut Tx) {
        self.pop_out_at(pane, None, tx);
    }

    /// 同 [`Self::pop_out`], 窗口开在 `position`, 为空时由系统决定
    ///
    /// `position` 是窗口左上角在桌面上的位置, 逻辑点
    pub(super) fn pop_out_at(&mut self, pane: PaneId, position: Option<(f64, f64)>, tx: &mut Tx) {
        // 独占的窗格被拿空时也会退出独占
        if let Some(live) = self.panes.take(pane) {
            self.open_popout(live, position, pane, tx);
        }
    }

    /// 把独立窗口里的直播放到窗格的某个位置, 关掉独立窗口
    ///
    /// 放到有直播的窗格中间时两者交换: 原来的直播换到新的独立窗口, 开在原来的位置
    pub(super) fn dock(&mut self, live: LiveId, target: PaneId, zone: Zone, tx: &mut Tx) {
        if !self.is_popped(live) {
            return;
        }

        let pane = match zone {
            Zone::Center => target,
            Zone::Edge(side) => match self.panes.split(target, side) {
                Ok(pane) => pane,
                Err(error) => {
                    tracing::warn!("放回窗格失败：{error}");
                    return;
                }
            },
        };
        let Some(popout) = self.take_popout(live) else {
            return;
        };

        // 关闭后还会调用 `popout_closed`, 那时已经找不到, 什么也不做
        popout.handle.close();
        if let Some(replaced) = self.panes.put(pane, popout.live) {
            self.open_popout(replaced, popout.position, pane, tx);
        }
    }

    /// 在新的独立窗口里播放 `live`, `origin` 是它原来所在的窗格
    fn open_popout(
        &mut self,
        live: Live,
        position: Option<(f64, f64)>,
        origin: PaneId,
        tx: &mut Tx,
    ) {
        let title = live
            .room
            .as_ref()
            .map_or_else(|| "直播".to_owned(), |room| room.name.clone());
        let spec = SharedWindowSpec::new(window_key(live.id), title, SIZE, view)
            .min_size(MIN_SIZE)
            .titlebar(Titlebar::new(TITLEBAR_HEIGHT).controls(false))
            .on_placement(MainWindow::popout_moved)
            .on_open_failed(MainWindow::popout_failed)
            .on_close(MainWindow::popout_closed);
        let spec = match position {
            Some(position) => spec.logical_position(position),
            None => spec,
        };
        let handle = tx.open_shared_window(spec);

        self.popouts.push(Popout {
            live,
            handle,
            is_on_top: false,
            position,
            origin,
            pixels: None,
            grab: None,
        });
    }

    /// 记住独立窗口移到了哪里, 界面不用变
    fn popout_moved(&mut self, placement: WindowPlacement, tx: &mut Tx) -> bool {
        let live = tx.window_key().and_then(live_of);
        let popout = self
            .popouts
            .iter_mut()
            .find(|popout| Some(popout.live.id) == live);
        if let Some(popout) = popout {
            popout.position = Some(placement.logical_position());
            popout.pixels = Some(placement.position);
        }

        false
    }

    /// 有空窗格时可以放回去
    pub(super) fn can_bring_back(&self) -> bool {
        self.panes.first_vacant().is_some()
    }

    /// 把直播放回窗格, 然后关掉独立窗口
    ///
    /// 原来的窗格还在并且空着时放回原处, 否则放进第一个空窗格; 没有空窗格时什么也不做
    pub(super) fn bring_back(&mut self, live: LiveId) {
        let Some(origin) = self
            .popouts
            .iter()
            .find(|popout| popout.live.id == live)
            .map(|popout| popout.origin)
        else {
            return;
        };
        let pane = Some(origin)
            .filter(|pane| self.panes.is_vacant(*pane))
            .or_else(|| self.panes.first_vacant());
        let Some(pane) = pane else {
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

/// 窗格拖到主窗口外 `screen` 处松手时, 新窗口左上角的位置, 逻辑点
///
/// `screen` 是物理像素, `scale` 是主窗口的缩放; 鼠标落在新窗口标题栏的中间, 松手后可以接着拖
pub(super) fn position_under(screen: (i32, i32), scale: f32) -> (f64, f64) {
    let scale = if scale > 0.0 { f64::from(scale) } else { 1.0 };
    let x = f64::from(screen.0) / scale - f64::from(SIZE.0) / 2.0;
    let y = f64::from(screen.1) / scale - f64::from(TITLEBAR_HEIGHT) / 2.0;

    (x, y)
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
    let live_id = live.id;
    let titlebar = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR_HEIGHT);
    // 最大化时用系统的移动, 拖动会先还原窗口; 平时自己移动, 见 `moving`
    let titlebar = if cx.is_maximized() {
        titlebar.window_drag()
    } else {
        titlebar
            .on_drag(move |window: &mut MainWindow, drag, _| window.drag_popout(live_id, drag))
            .on_double_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized())
    };
    let content = pane::live_layers(window, live, width, reserved)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        // 拖动画面放回主窗口的窗格; 拖标题栏仍是移动窗口
        .drag_payload(Docking(live_id))
        .drag_preview(move |window: &MainWindow| rearrange::dragged_label(window, live_id))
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
    fn popout_opens_with_its_titlebar_under_the_pointer() {
        let (x, y) = position_under((2000, 1000), 2.0);
        let center = (
            x + f64::from(SIZE.0) / 2.0,
            y + f64::from(TITLEBAR_HEIGHT) / 2.0,
        );
        assert_eq!(center, (1000.0, 500.0));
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
