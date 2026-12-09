use blm_ui::{capsule, icon_button, icons, selected, theme};
use rune::{El, Tx, row};

use super::{MainWindow, Overlay};

/// 鼠标离顶部这么近时显示
const REVEAL_HEIGHT: f32 = 56.0;

/// 胶囊和窗口边缘的距离
const MARGIN: f32 = 8.0;

/// 按钮的数量
const BUTTON_COUNT: f32 = 5.0;

/// 胶囊的宽度
const CAPSULE_WIDTH: f32 = theme::ICON_BUTTON * BUTTON_COUNT
    + theme::CAPSULE_GAP * (BUTTON_COUNT - 1.0)
    + theme::CAPSULE_PADDING * 2.0;

/// 窗口按钮占用的宽度, 右上角窗格的名字要让开
pub(super) const WIDTH: f32 = CAPSULE_WIDTH + MARGIN * 2.0;

/// 生成窗口按钮, 没有直播时一直显示
pub(super) fn view(window: &MainWindow, is_maximized: bool) -> El {
    let maximize = if is_maximized { "还原" } else { "最大化" };
    let layout = icon_button("caption/layout", &icons::LAYOUT, "窗格布局").on_press(
        |window: &mut MainWindow| {
            window.overlay = Some(Overlay::Layouts {
                // 放不下时弹层换到点的左边, 正好和胶囊右边缘对齐
                x: window.size.0 - MARGIN,
                y: MARGIN + theme::CAPSULE,
            });
        },
    );
    let pin_label = if window.is_on_top {
        "取消置顶"
    } else {
        "置顶"
    };
    let pin =
        icon_button("caption/pin", &icons::PIN, pin_label).on_press(MainWindow::toggle_on_top);
    let pin = selected(pin, window.is_on_top);
    let minimize = icon_button("caption/minimize", &icons::MINIMIZE, "最小化")
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.minimize());
    let maximize = icon_button("caption/maximize", &icons::MAXIMIZE, maximize)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized());
    let close = icon_button("caption/close", &icons::CLOSE, "关闭")
        .hover_fill(theme::CLOSE)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.close_window());

    let is_choosing_layout = matches!(window.overlay, Some(Overlay::Layouts { .. }));
    let is_visible = window.is_near_top || is_choosing_layout || window.panes.is_empty();
    let buttons = capsule("caption/buttons", [layout, pin, minimize, maximize, close])
        .pin(None, Some(MARGIN), Some(MARGIN), None)
        .opacity(if is_visible { 1.0 } else { 0.0 })
        .opacity_motion(theme::ENTER);

    // 这一层只感知鼠标, 不拦住下面窗格的操作
    row()
        .key("caption")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(REVEAL_HEIGHT)
        .on_hover_change(|window: &mut MainWindow, is_inside, _| window.is_near_top = is_inside)
        .child(buttons)
}
