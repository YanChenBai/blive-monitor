use blm_ui::{capsule, icon_button, icons, pressable, selected, theme};
use rune::{El, Tx, el, row};

use super::search::Purpose;
use super::{MainWindow, Overlay};

/// 鼠标离顶部这么近时显示
const REVEAL_HEIGHT: f32 = 56.0;

/// 胶囊和窗口边缘的距离
const MARGIN: f32 = 8.0;

/// 功能按钮和窗口按钮之间的竖线, 包括两边的空白
const DIVIDER_WIDTH: f32 = 9.0;

/// 竖线的高度
const DIVIDER_HEIGHT: f32 = 18.0;

/// 账号头像的大小
const AVATAR: f32 = 26.0;

/// 胶囊里按钮的数量, 不算竖线
const BUTTONS: u8 = 8;

/// 生成右上角的按钮: 账号头像, 搜索, 调音台, 一条竖线, 然后是布局和窗口按钮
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
    let layout = icon_button("caption/layout", &icons::LAYOUT, "窗格布局")
        .on_press(|window: &mut MainWindow| window.open_layouts(None));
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

    // 布局弹层挂在按钮下面, 打开时按钮不能消失
    let is_choosing_layout = matches!(window.overlay, Some(Overlay::Layouts { at: None }));
    let is_visible = window.is_near_top || is_choosing_layout || window.panes.is_empty();
    let buttons = [
        account, search, mixer, divider, layout, pin, minimize, maximize, close,
    ];
    let buttons = capsule("caption/buttons", buttons)
        .opacity(if is_visible { 1.0 } else { 0.0 })
        .opacity_motion(theme::ENTER);

    // 这一层只感知鼠标, 不拦住下面窗格的操作
    row()
        .key("caption")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(REVEAL_HEIGHT)
        .justify_end()
        .items_start()
        .pt(MARGIN)
        .pr(MARGIN)
        .on_hover_change(|window: &mut MainWindow, is_inside, _| window.is_near_top = is_inside)
        .child(buttons)
}

/// 胶囊在页面里的左右边缘, 胶囊靠右
///
/// 窗格顶部的名字要给它让出位置
pub(super) fn span(page_width: f32) -> (f32, f32) {
    let buttons = f32::from(BUTTONS);
    // 按钮和竖线之间都有间隔
    let width = buttons * theme::ICON_BUTTON
        + DIVIDER_WIDTH
        + buttons * theme::CAPSULE_GAP
        + theme::CAPSULE_PADDING * 2.0;
    let right = page_width - MARGIN;

    (right - width, right)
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
