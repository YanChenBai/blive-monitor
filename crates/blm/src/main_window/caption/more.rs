//! 窗口窄时把顶部不常用的按钮收进"更多"菜单, 账号和窗口按钮一直留着

use blm_ui::{icons, menu_item, menu_panel, popover};
use rune::{Align, El, Icon, Side, Tx};

use super::{CAPSULE_SPACING, MARGIN, capsule_width};
use crate::main_window::MainWindow;
use crate::main_window::rooms::Page;
use crate::main_window::search::Purpose;

/// 放不下时收起的顺序, 越靠前越先收起
const DROP_ORDER: [Extra; 6] = [
    Extra::Pin,
    Extra::Layout,
    Extra::Add,
    Extra::Refresh,
    Extra::Mixer,
    Extra::Search,
];

/// 窗口窄时可以收进菜单的按钮
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::main_window) enum Extra {
    /// 置顶
    Pin,

    /// 窗格布局, 只在窗格页
    Layout,

    /// 添加直播间, 只在直播间页
    Add,

    /// 刷新开播状态, 只在直播间页
    Refresh,

    /// 调音台
    Mixer,

    /// 搜索
    Search,
}

impl Extra {
    /// 这一页有没有这个按钮
    fn is_on(self, page: Page) -> bool {
        match self {
            Self::Layout => page == Page::Panes,
            Self::Add | Self::Refresh => page == Page::Rooms,
            Self::Pin | Self::Mixer | Self::Search => true,
        }
    }

    /// 菜单里的图标和文字
    fn item(self, window: &MainWindow) -> (&'static Icon, &'static str) {
        match self {
            Self::Pin if window.is_on_top => (&icons::PIN, "取消置顶"),
            Self::Pin => (&icons::PIN, "置顶"),
            Self::Layout => (&icons::LAYOUT, "窗格布局"),
            Self::Add => (&icons::PLUS, "添加直播间"),
            Self::Refresh => (&icons::REFRESH, "刷新开播状态"),
            Self::Mixer => (&icons::MIXER, "调音台"),
            Self::Search => (&icons::SEARCH, "搜索"),
        }
    }

    /// 在菜单里点了以后做的事
    fn run(self, window: &mut MainWindow, tx: &mut Tx) {
        match self {
            Self::Pin => window.toggle_on_top(),
            Self::Layout => window.open_layouts(None),
            Self::Add | Self::Search => {
                window.open_at_press(tx, |window| window.open_search(Purpose::Add(None)));
            }
            Self::Refresh => window.refresh_rooms(),
            Self::Mixer => window.open_at_press(tx, MainWindow::open_mixer),
        }
    }
}

/// 窗口宽 `window_width`, 左边换页胶囊宽 `pages_width` 时要收起哪些按钮
pub(super) fn collapsed(page: Page, window_width: f32, pages_width: f32) -> Vec<Extra> {
    let available = window_width - MARGIN * 2.0 - pages_width - CAPSULE_SPACING;
    let mut hidden = Vec::new();
    for extra in DROP_ORDER.into_iter().filter(|extra| extra.is_on(page)) {
        if right_width(page, &hidden) <= available {
            break;
        }
        hidden.push(extra);
    }

    hidden
}

/// 收起 `hidden` 以后右边两个胶囊合起来有多宽
pub(super) fn right_width(page: Page, hidden: &[Extra]) -> f32 {
    let is_shown = |extra: &&Extra| extra.is_on(page) && !hidden.contains(extra);
    let actions = [Extra::Layout, Extra::Add, Extra::Refresh]
        .iter()
        .filter(is_shown)
        .count();
    let actions_width = match u8::try_from(actions) {
        Ok(0) | Err(_) => 0.0,
        Ok(count) => capsule_width(count, 0) + CAPSULE_SPACING,
    };

    // 账号, 最小化, 最大化, 关闭一直都在, 加上没收起的和"更多"
    let extras = [Extra::Search, Extra::Mixer, Extra::Pin]
        .iter()
        .filter(is_shown)
        .count();
    let more = usize::from(!hidden.is_empty());
    let buttons = u8::try_from(4 + extras + more).unwrap_or(u8::MAX);

    actions_width + capsule_width(buttons, 1)
}

/// 收起的按钮列成的菜单, 挂在"更多"按钮下面
pub(in crate::main_window) fn menu(window: &MainWindow) -> El {
    let items = super::hidden(window).into_iter().map(|extra| {
        let (glyph, label) = extra.item(window);
        menu_item(format!("caption/more/{extra:?}"), glyph, label).on_press_tx(
            move |window: &mut MainWindow, tx: &mut Tx| {
                // 先关菜单, 操作可以接着打开别的弹层
                window.close_overlay();
                extra.run(window, tx);
            },
        )
    });

    popover(
        "caption/menu",
        super::MORE_KEY,
        Side::Bottom,
        Align::End,
        menu_panel("更多", items),
        MainWindow::close_overlay,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 左边换页胶囊的宽度, 大约是展开一个标签时
    const PAGES: f32 = 150.0;

    #[test]
    fn wide_window_keeps_every_button() {
        assert!(collapsed(Page::Panes, 1600.0, PAGES).is_empty());
    }

    #[test]
    fn pin_is_collapsed_first() {
        let full = right_width(Page::Panes, &[]);
        let width = MARGIN * 2.0 + PAGES + CAPSULE_SPACING + full - 1.0;
        assert_eq!(
            collapsed(Page::Panes, width, PAGES).first(),
            Some(&Extra::Pin)
        );
    }

    #[test]
    fn narrowest_window_collapses_everything_on_the_page() {
        let hidden = collapsed(Page::Rooms, 0.0, PAGES);
        assert_eq!(hidden.len(), 5);
    }

    #[test]
    fn collapsed_buttons_fit_the_window() {
        let width = 480.0;
        let hidden = collapsed(Page::Rooms, width, PAGES);
        let used = MARGIN * 2.0 + PAGES + CAPSULE_SPACING + right_width(Page::Rooms, &hidden);
        assert!(used <= width);
    }
}
