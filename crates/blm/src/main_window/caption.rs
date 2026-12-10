use blm_ui::{capsule, icon_button, icons, pressable, selected, theme};
use rune::{El, Icon, Tx, el, row, spacer};

use super::rooms::{self, Page};
use super::search::Purpose;
use super::{MainWindow, Overlay};

/// 鼠标离顶部这么近时显示
pub(super) const REVEAL_HEIGHT: f32 = 56.0;

/// 胶囊和窗口边缘的距离
pub(super) const MARGIN: f32 = 8.0;

/// 功能按钮和窗口按钮之间的竖线, 包括两边的空白
const DIVIDER_WIDTH: f32 = 9.0;

/// 竖线的高度
const DIVIDER_HEIGHT: f32 = 18.0;

/// 账号头像的大小
const AVATAR: f32 = 26.0;

/// 常驻胶囊里按钮的数量, 不算竖线
const RESIDENT_BUTTONS: u8 = 7;

/// 窗格页专属的按钮数量, 只有布局
const PANES_BUTTONS: u8 = 1;

/// 左边胶囊里换页标签的数量
const PAGES: u8 = 2;

/// 右边两个胶囊之间的距离
const CAPSULE_SPACING: f32 = 8.0;

/// 生成顶部的胶囊
///
/// 左上角是换页的标签; 右上角先是当前页专属的操作, 再是常驻的:
/// 账号头像, 一条竖线, 搜索, 调音台, 置顶和窗口按钮
///
/// 鼠标靠近顶部, 没有直播, 或者在直播间页时显示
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
    let panes = page_tab(window, Page::Panes, &icons::PANES, "窗格");
    let rooms = page_tab(window, Page::Rooms, &icons::ROOMS, "直播间");

    let maximize = if is_maximized { "还原" } else { "最大化" };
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
    let is_visible = window.is_near_top
        || is_choosing_layout
        || window.panes.is_empty()
        || window.page == Page::Rooms;
    let opacity = if is_visible { 1.0 } else { 0.0 };
    let fade = |capsule: El| capsule.opacity(opacity).opacity_motion(theme::ENTER);
    let pages = fade(capsule("caption/pages", [panes, rooms]));
    let actions = fade(capsule("caption/actions", page_actions(window)));
    let resident = [
        account, divider, search, mixer, pin, minimize, maximize, close,
    ];
    let resident = fade(capsule("caption/buttons", resident));

    // 这一层只感知鼠标, 不拦住下面窗格的操作
    row()
        .key("caption")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(REVEAL_HEIGHT)
        .items_start()
        .pt(MARGIN)
        .px(MARGIN)
        .on_hover_change(|window: &mut MainWindow, is_inside, _| window.is_near_top = is_inside)
        .child(pages)
        .child(spacer())
        .child(actions)
        .child(el().w(CAPSULE_SPACING))
        .child(resident)
}

/// 窗格页时右边两个胶囊合起来在页面里的左右边缘
///
/// 窗格顶部的名字要给它让出位置
pub(super) fn span(page_width: f32) -> (f32, f32) {
    let width =
        capsule_width(PANES_BUTTONS, 0) + CAPSULE_SPACING + capsule_width(RESIDENT_BUTTONS, 1);
    let right = page_width - MARGIN;

    (right - width, right)
}

/// 左边换页胶囊的右边缘, 窗格顶部的名字从这里往右排
pub(super) fn pages_right() -> f32 {
    MARGIN + capsule_width(PAGES, 0)
}

/// 装着 `buttons` 个按钮和 `dividers` 条竖线的胶囊有多宽
fn capsule_width(buttons: u8, dividers: u8) -> f32 {
    let items = f32::from(buttons) + f32::from(dividers);

    f32::from(buttons) * theme::ICON_BUTTON
        + f32::from(dividers) * DIVIDER_WIDTH
        + (items - 1.0) * theme::CAPSULE_GAP
        + theme::CAPSULE_PADDING * 2.0
}

/// 当前页专属的操作: 窗格页是布局, 直播间页是刷新和添加
fn page_actions(window: &MainWindow) -> Vec<El> {
    match window.page {
        Page::Panes => vec![
            icon_button("caption/layout", &icons::LAYOUT, "窗格布局")
                .on_press(|window: &mut MainWindow| window.open_layouts(None)),
        ],
        Page::Rooms => rooms::actions(window),
    }
}

/// 换页的标签, 当前页显示为选中
fn page_tab(window: &MainWindow, page: Page, glyph: &'static Icon, label: &str) -> El {
    let key = match page {
        Page::Panes => "caption/page/panes",
        Page::Rooms => "caption/page/rooms",
    };
    let tab = icon_button(key, glyph, label)
        .on_press(move |window: &mut MainWindow| window.show_page(page));

    selected(tab, window.page == page)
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
