use blm_ui::{icon_button, icons, selected, theme};
use rune::{Color, El, Icon, Tx, row};

use super::{MainWindow, Overlay, TITLEBAR_HEIGHT};

/// 鼠标离顶部这么近时显示
const REVEAL_HEIGHT: f32 = 48.0;

/// 一个按钮的宽度, 和系统的窗口按钮接近
const BUTTON_WIDTH: f32 = 44.0;

/// 按钮的数量
const BUTTON_COUNT: f32 = 5.0;

/// 按钮后面渐变最深处的不透明度, 画面很亮时按钮也看得清
const SHADE: f32 = 0.6;

/// 渐变比按钮多出的高度, 让下边缘过渡得柔和
const SHADE_EXTRA: f32 = 16.0;

/// 窗口按钮占用的宽度, 右上角窗格的名字要让开
pub(super) const WIDTH: f32 = BUTTON_WIDTH * BUTTON_COUNT;

/// 生成窗口按钮, 没有直播时一直显示
pub(super) fn view(window: &MainWindow, is_maximized: bool) -> El {
    let maximize = if is_maximized { "还原" } else { "最大化" };
    let layout =
        button("caption/layout", &icons::LAYOUT, "窗格布局").on_press(|window: &mut MainWindow| {
            window.overlay = Some(Overlay::Layouts {
                x: window.size.0 - WIDTH,
                y: TITLEBAR_HEIGHT,
            });
        });
    let pin_label = if window.is_on_top {
        "取消置顶"
    } else {
        "置顶"
    };
    let pin = button("caption/pin", &icons::PIN, pin_label).on_press(MainWindow::toggle_on_top);
    let pin = selected(pin, window.is_on_top);
    let minimize = button("caption/minimize", &icons::MINIMIZE, "最小化")
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.minimize());
    let maximize = button("caption/maximize", &icons::MAXIMIZE, maximize)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized());
    let close = button("caption/close", &icons::CLOSE, "关闭")
        .hover_fill(theme::CLOSE)
        .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.close_window());

    let is_choosing_layout = matches!(window.overlay, Some(Overlay::Layouts { .. }));
    let is_visible = window.is_near_top || is_choosing_layout || window.panes.is_empty();
    let buttons = row()
        .key("caption/buttons")
        .pin(None, Some(0.0), Some(0.0), None)
        .items_start()
        .pb(SHADE_EXTRA)
        .pl(SHADE_EXTRA)
        .gradient(Color::BLACK.alpha(SHADE), Color::TRANSPARENT)
        .corners([0.0, 0.0, 0.0, SHADE_EXTRA * 2.0])
        .opacity(if is_visible { 1.0 } else { 0.0 })
        .opacity_motion(theme::ENTER)
        .children([layout, pin, minimize, maximize, close]);

    // 这一层只感知鼠标, 不拦住下面窗格的操作
    row()
        .key("caption")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(REVEAL_HEIGHT)
        .on_hover_change(|window: &mut MainWindow, is_inside, _| window.is_near_top = is_inside)
        .child(buttons)
}

/// 和标题栏一样高的直角按钮
fn button(key: &str, glyph: &'static Icon, label: &str) -> El {
    icon_button(key, glyph, label)
        .size(BUTTON_WIDTH, TITLEBAR_HEIGHT)
        .radius(0.0)
}
