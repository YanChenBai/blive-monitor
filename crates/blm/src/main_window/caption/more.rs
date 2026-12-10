//! 窗口窄时把顶部的按钮收成省略号: 当前页的操作在自己的胶囊里收成一个,
//! 常驻胶囊里不常用的收进另一个, 账号和窗口按钮一直留着

use blm_ui::{icons, menu_item, menu_panel, popover};
use rune::{Align, El, Icon, Side, Tx};

use super::{CAPSULE_SPACING, MARGIN, capsule_width};
use crate::main_window::MainWindow;
use crate::main_window::rooms::Page;
use crate::main_window::search::Purpose;

/// 当前页的操作收起后的省略号按钮, 菜单挂在它下面
pub(super) const ACTIONS_KEY: &str = "caption/actions/more";

/// 常驻胶囊里的省略号按钮, 菜单挂在它下面
pub(super) const BUTTONS_KEY: &str = "caption/more";

/// 当前页的操作收起以后, 常驻胶囊里放不下时收起的顺序, 越靠前越先收起
const DROP_ORDER: [Extra; 3] = [Extra::Pin, Extra::Mixer, Extra::Search];

/// 窗口账号, 最小化, 最大化, 关闭这四个一直都在
const KEPT_BUTTONS: usize = 4;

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

/// 哪个省略号的菜单
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::main_window) enum Menu {
    /// 当前页的操作
    Actions,

    /// 常驻胶囊里收起的按钮
    Buttons,
}

/// 窗口放不下时收起了哪些按钮
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Collapsed {
    /// 当前页的操作收成了一个省略号
    pub(super) actions: bool,

    /// 常驻胶囊里收起的按钮, 按收起的先后
    pub(super) buttons: Vec<Extra>,
}

impl Extra {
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

impl Collapsed {
    /// 收起以后右边两个胶囊合起来有多宽
    pub(super) fn right_width(&self, page: Page) -> f32 {
        let actions = match (self.actions, page_actions(page).len()) {
            (_, 0) => 0,
            (true, _) => 1,
            (false, count) => count,
        };
        let actions_width = match u8::try_from(actions) {
            Ok(0) | Err(_) => 0.0,
            Ok(count) => capsule_width(count, 0) + CAPSULE_SPACING,
        };

        let shown = DROP_ORDER.len() - self.buttons.len();
        let more = usize::from(!self.buttons.is_empty());
        let buttons = u8::try_from(KEPT_BUTTONS + shown + more).unwrap_or(u8::MAX);

        actions_width + capsule_width(buttons, 1)
    }
}

/// 这一页专属的操作, 按在胶囊里的顺序
pub(super) fn page_actions(page: Page) -> &'static [Extra] {
    match page {
        Page::Panes => &[Extra::Layout],
        Page::Rooms => &[Extra::Refresh, Extra::Add],
    }
}

/// 窗口宽 `window_width`, 左边换页胶囊宽 `pages_width` 时要收起哪些按钮
///
/// 先把当前页的操作收成一个省略号, 还放不下再收常驻胶囊里的;
/// 只有一个操作时收起也省不出地方, 不收
pub(super) fn collapsed(page: Page, window_width: f32, pages_width: f32) -> Collapsed {
    let available = window_width - MARGIN * 2.0 - pages_width - CAPSULE_SPACING;
    let mut collapsed = Collapsed::default();
    if collapsed.right_width(page) <= available {
        return collapsed;
    }

    collapsed.actions = page_actions(page).len() > 1;
    for extra in DROP_ORDER {
        if collapsed.right_width(page) <= available {
            break;
        }
        collapsed.buttons.push(extra);
    }

    collapsed
}

/// 省略号点开的菜单
pub(in crate::main_window) fn menu(window: &MainWindow, menu: Menu) -> El {
    let collapsed = super::collapsed(window);
    let (anchor, extras) = match menu {
        Menu::Actions => (ACTIONS_KEY, page_actions(window.page).to_vec()),
        Menu::Buttons => (BUTTONS_KEY, collapsed.buttons),
    };
    let items = extras.into_iter().map(|extra| {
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
        anchor,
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

    /// 什么都不收起时正好放得下的窗口宽度
    fn full_width(page: Page) -> f32 {
        MARGIN * 2.0 + PAGES + CAPSULE_SPACING + Collapsed::default().right_width(page)
    }

    #[test]
    fn wide_window_keeps_every_button() {
        assert_eq!(collapsed(Page::Rooms, 1600.0, PAGES), Collapsed::default());
    }

    #[test]
    fn page_actions_collapse_before_resident_buttons() {
        let hidden = collapsed(Page::Rooms, full_width(Page::Rooms) - 1.0, PAGES);
        assert_eq!(
            hidden,
            Collapsed {
                actions: true,
                buttons: Vec::new(),
            }
        );
    }

    #[test]
    fn single_page_action_is_not_collapsed() {
        let hidden = collapsed(Page::Panes, full_width(Page::Panes) - 1.0, PAGES);
        assert!(!hidden.actions);
    }

    #[test]
    fn pin_is_the_first_resident_button_collapsed() {
        let hidden = collapsed(Page::Panes, full_width(Page::Panes) - 1.0, PAGES);
        assert_eq!(hidden.buttons.first(), Some(&Extra::Pin));
    }

    #[test]
    fn narrowest_window_collapses_every_resident_extra() {
        let hidden = collapsed(Page::Rooms, 0.0, PAGES);
        assert_eq!(hidden.buttons.len(), DROP_ORDER.len());
    }

    #[test]
    fn collapsed_buttons_fit_the_window() {
        let width = 480.0;
        let hidden = collapsed(Page::Rooms, width, PAGES);
        let used = MARGIN * 2.0 + PAGES + CAPSULE_SPACING + hidden.right_width(Page::Rooms);
        assert!(used <= width);
    }
}
