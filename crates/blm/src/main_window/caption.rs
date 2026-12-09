use blm_ui::{capsule, icon_button, icons, pressable, selected, theme};
use rune::{El, Tx, el, row};

use super::search::Purpose;
use super::{MainWindow, Overlay};

/// 鼠标离顶部这么近时显示
const REVEAL_HEIGHT: f32 = 56.0;

/// 胶囊和窗口边缘的距离
const MARGIN: f32 = 8.0;

/// 按钮的数量
const BUTTON_COUNT: f32 = 8.0;

/// 功能按钮和窗口按钮之间的竖线, 包括两边的空白
const DIVIDER_WIDTH: f32 = 9.0;

/// 竖线的高度
const DIVIDER_HEIGHT: f32 = 18.0;

/// 账号头像的大小
const AVATAR: f32 = 26.0;

/// 胶囊的宽度; 竖线也算一个元素, 所以间隔比按钮多一个
const CAPSULE_WIDTH: f32 = theme::ICON_BUTTON * BUTTON_COUNT
    + DIVIDER_WIDTH
    + theme::CAPSULE_GAP * BUTTON_COUNT
    + theme::CAPSULE_PADDING * 2.0;

/// 顶部按钮占用的宽度, 右上角窗格的名字要让开
pub(super) const WIDTH: f32 = CAPSULE_WIDTH + MARGIN * 2.0;

/// 生成顶部的按钮: 左边是搜索, 调音台和账号, 右边是窗口按钮
///
/// 鼠标靠近顶部, 或者没有直播时显示
pub(super) fn view(window: &MainWindow, is_maximized: bool) -> El {
    let search = icon_button("caption/search", &icons::SEARCH, "搜索 (Ctrl+K)").on_press_tx(
        |window: &mut MainWindow, tx: &mut Tx| {
            window.open_at_press(tx, |window| window.open_search(Purpose::Add(None)));
        },
    );
    let mixer = icon_button("caption/mixer", &icons::MIXER, "调音台").on_press_tx(
        |window: &mut MainWindow, tx: &mut Tx| window.open_at_press(tx, MainWindow::open_mixer),
    );
    let account = account_button(window).on_press_tx(|window: &mut MainWindow, tx: &mut Tx| {
        window.open_at_press(tx, MainWindow::open_accounts);
    });
    let divider = el()
        .w(DIVIDER_WIDTH)
        .h(DIVIDER_HEIGHT)
        .center()
        .child(el().w(1.0).h_full().fill(theme::HOVER_RIM));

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
    let buttons = [
        search, mixer, account, divider, layout, pin, minimize, maximize, close,
    ];
    let buttons = capsule("caption/buttons", buttons)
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

/// 默认账号的头像, 没有登录时是人形图标
fn account_button(window: &MainWindow) -> El {
    let Some(account) = window.accounts.default_account() else {
        return icon_button("caption/account", &icons::USER, "登录");
    };

    pressable(row(), "caption/account", "账号")
        .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
        .radius(theme::ICON_BUTTON / 2.0)
        .help(account.name.as_str())
        .child(window.picture(&account.name, &account.avatar_url, AVATAR))
}
