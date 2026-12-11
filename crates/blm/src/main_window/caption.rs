use std::sync::OnceLock;

use blm_ui::{capsule, icon_button, icons, pressable, selected, theme};
use rune::text::measure;
use rune::{El, Icon, Transition, Tx, el, row, spacer, text};

use self::more::{Collapsed, Extra, Menu};
use super::rooms::{self, Page};
use super::search::Purpose;
use super::{MainWindow, Overlay};

pub(super) mod more;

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

/// 布局按钮的标识, 布局弹层挂在它下面
///
/// 窗格页只有这一个操作, 收起也省不出地方, 所以它一直在
pub(super) const LAYOUT_KEY: &str = "caption/layout";

/// 左边胶囊里换页标签的数量
const PAGES: u8 = 2;

/// 标签里图标左边的空白, 和图标按钮里的一样, 展开时图标不移动
const TAB_ICON_INSET: f32 = (theme::ICON_BUTTON - theme::ICON) / 2.0;

/// 标签里图标和文字之间的距离
const TAB_LABEL_GAP: f32 = 6.0;

/// 标签里文字右边的空白
const TAB_LABEL_PADDING: f32 = 12.0;

/// 标签里文字和个数之间的距离
const TAB_COUNT_GAP: f32 = 4.0;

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
    let panes = page_tab(window, Page::Panes);
    let rooms = page_tab(window, Page::Rooms);

    let pin_label = if window.is_on_top {
        "取消置顶"
    } else {
        "置顶"
    };
    let pin =
        icon_button("caption/pin", &icons::PIN, pin_label).on_press(MainWindow::toggle_on_top);
    let pin = selected(pin, window.is_on_top);
    let more = more_button(window, Menu::Buttons);
    let [minimize, maximize, close] = window_buttons(is_maximized);

    // 布局弹层和更多菜单挂在按钮下面, 打开时按钮不能消失
    let is_choosing_layout = matches!(
        window.overlay,
        Some(Overlay::Layouts { at: None } | Overlay::CaptionMenu(_))
    );
    let is_visible = window.is_near_top
        || is_choosing_layout
        || window.panes.is_empty()
        || window.page == Page::Rooms;
    let opacity = if is_visible { 1.0 } else { 0.0 };
    let fade = |capsule: El| capsule.opacity(opacity).opacity_motion(theme::ENTER);
    let pages = fade(capsule("caption/pages", [panes, rooms]).frame_motion(theme::POP));
    // 窗口窄时当前页的操作在自己的胶囊里收成省略号, 还不够再收常驻胶囊里的
    let collapsed = collapsed(window);
    let is_shown = |extra: Extra| !collapsed.buttons.contains(&extra);
    let actions = if collapsed.actions {
        vec![more_button(window, Menu::Actions)]
    } else {
        page_actions(window)
    };
    let actions = (!actions.is_empty()).then(|| {
        let capsule = fade(capsule("caption/actions", actions));
        row().child(capsule).child(el().w(CAPSULE_SPACING))
    });
    let resident = [
        Some(account),
        Some(divider),
        is_shown(Extra::Search).then_some(search),
        is_shown(Extra::Mixer).then_some(mixer),
        is_shown(Extra::Pin).then_some(pin),
        (!collapsed.buttons.is_empty()).then_some(more),
        Some(minimize),
        Some(maximize),
        Some(close),
    ];
    let resident = fade(capsule("caption/buttons", resident.into_iter().flatten()));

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
        .children(actions)
        .child(resident)
}

/// 最小化, 最大化和关闭, 窗口再窄也一直留着
fn window_buttons(is_maximized: bool) -> [El; 3] {
    let maximize = if is_maximized { "还原" } else { "最大化" };

    [
        icon_button("caption/minimize", &icons::MINIMIZE, "最小化")
            .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.minimize()),
        icon_button("caption/maximize", &icons::MAXIMIZE, maximize)
            .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.toggle_maximized()),
        icon_button("caption/close", &icons::CLOSE, "关闭")
            .hover_fill(theme::CLOSE)
            .on_press_tx(|_: &mut MainWindow, tx: &mut Tx| tx.close_window()),
    ]
}

/// 窗口放不下, 收成省略号的按钮
fn collapsed(window: &MainWindow) -> Collapsed {
    more::collapsed(window.page, window.size.0, pages_width(window))
}

/// 省略号按钮, 点开列出收起的按钮
fn more_button(window: &MainWindow, menu: Menu) -> El {
    let key = match menu {
        Menu::Actions => more::ACTIONS_KEY,
        Menu::Buttons => more::BUTTONS_KEY,
    };
    let button = icon_button(key, &icons::MORE, "更多").on_press(move |window: &mut MainWindow| {
        window.flyout.close();
        window.overlay = Some(Overlay::CaptionMenu(menu));
    });

    selected(button, window.overlay == Some(Overlay::CaptionMenu(menu)))
}

/// 左边换页胶囊的宽度, 当前页的标签展开
fn pages_width(window: &MainWindow) -> f32 {
    let expanded = match window.page {
        Page::Panes => tab_width(Tab::PANES.label, None),
        Page::Rooms => {
            let count = window.library.rooms().len().to_string();
            tab_width(Tab::ROOMS.label, Some(&count))
        }
    };

    capsule_width(PAGES, 0) + expanded - theme::ICON_BUTTON
}

/// 右边两个胶囊合起来在页面里的左右边缘
///
/// 窗格顶部的名字要给它让出位置
pub(super) fn span(window: &MainWindow) -> (f32, f32) {
    let width = collapsed(window).right_width(window.page);
    let right = window.size.0 - MARGIN;

    (right - width, right)
}

/// 窗格页时左边换页胶囊的右边缘, 窗格顶部的名字从这里往右排
pub(super) fn pages_right() -> f32 {
    let expanded = tab_width(Tab::PANES.label, None) - theme::ICON_BUTTON;

    MARGIN + capsule_width(PAGES, 0) + expanded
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
///
/// 顺序和 [`more::page_actions`] 一致
fn page_actions(window: &MainWindow) -> Vec<El> {
    match window.page {
        Page::Panes => vec![
            icon_button(LAYOUT_KEY, &icons::LAYOUT, "窗格布局")
                .on_press(|window: &mut MainWindow| window.open_layouts(None)),
        ],
        Page::Rooms => rooms::actions(window).into(),
    }
}

/// 换页标签的图标和名字
struct Tab {
    /// 图标
    glyph: &'static Icon,

    /// 名字, 选中时显示在图标右边
    label: &'static str,
}

impl Tab {
    /// 窗格页
    const PANES: Self = Self {
        glyph: &icons::PANES,
        label: "窗格",
    };

    /// 直播间页
    const ROOMS: Self = Self {
        glyph: &icons::ROOMS,
        label: "直播间",
    };
}

/// 换页的标签: 平时只有图标, 选中时展开, 图标右边显示名字
///
/// 直播间页的标签展开时还显示直播间的个数
fn page_tab(window: &MainWindow, page: Page) -> El {
    let (key, tab, count) = match page {
        Page::Panes => ("caption/page/panes", Tab::PANES, None),
        Page::Rooms => (
            "caption/page/rooms",
            Tab::ROOMS,
            Some(window.library.rooms().len()),
        ),
    };
    let is_current = window.page == page;
    let count = count.map(|count| count.to_string());

    let label = is_current.then(|| {
        row()
            .key(format!("{key}/label"))
            .items_center()
            .gap(TAB_COUNT_GAP)
            .transition(Transition::opacity())
            .transition_motion(theme::ENTER, theme::EXIT)
            .child(
                text(tab.label)
                    .font(theme::TEXT_STRONG)
                    .color(theme::FOREGROUND)
                    .nowrap(),
            )
            .children(count.as_deref().map(|count| {
                text(count)
                    .font(theme::TEXT_SMALL)
                    .color(theme::MUTED)
                    .nowrap()
            }))
    });
    let width = if is_current {
        tab_width(tab.label, count.as_deref())
    } else {
        theme::ICON_BUTTON
    };

    let tab = icon_button(key, tab.glyph, tab.label)
        .w(width)
        .justify_start()
        .pl(TAB_ICON_INSET)
        .gap(TAB_LABEL_GAP)
        .clip_rounded(theme::ICON_BUTTON / 2.0)
        .frame_motion(theme::POP)
        .on_press(move |window: &mut MainWindow| window.show_page(page))
        .children(label);

    selected(tab, is_current)
}

/// 选中的标签有多宽: 图标, 名字和个数
fn tab_width(label: &str, count: Option<&str>) -> f32 {
    let label_width = cached_tab_label_width(label);
    let count_width = count.map_or(0.0, |count| {
        let (width, _) = measure(count, &[], theme::TEXT_SMALL, None);
        width + TAB_COUNT_GAP
    });

    TAB_ICON_INSET + theme::ICON + TAB_LABEL_GAP + label_width + count_width + TAB_LABEL_PADDING
}

/// 缓存固定页签文字的测量宽度, 避免每次重绘反复排版
fn cached_tab_label_width(label: &str) -> f32 {
    static PANES: OnceLock<f32> = OnceLock::new();
    static ROOMS: OnceLock<f32> = OnceLock::new();

    if label == Tab::PANES.label {
        *PANES.get_or_init(|| measure(label, &[], theme::TEXT_STRONG, None).0)
    } else if label == Tab::ROOMS.label {
        *ROOMS.get_or_init(|| measure(label, &[], theme::TEXT_STRONG, None).0)
    } else {
        measure(label, &[], theme::TEXT_STRONG, None).0
    }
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
