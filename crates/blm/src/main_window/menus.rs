use blm_layout::{Layout, MAX_PANES, PaneId, Preset, Side};
use blm_ui::{
    disabled, icons, menu_directions, menu_item, menu_panel, menu_separator, popover, theme,
};
use rune::{Align, Cursor, El, el, row};

use super::search::Purpose;
use super::{MainWindow, Overlay};
use crate::live::Live;

/// 弹层对齐的元素, 放在鼠标的位置
const ANCHOR: &str = "menu-anchor";

/// 可以选择的布局和读屏软件读出的名字
const PRESETS: [(Preset, &str); 8] = [
    (Preset::One, "1 格"),
    (Preset::Four, "4 格"),
    (Preset::Six, "6 格"),
    (Preset::Nine, "9 格"),
    (Preset::Twelve, "12 格"),
    (Preset::OneLargeFive, "1 大 5 小"),
    (Preset::OneLargeSeven, "1 大 7 小"),
    (Preset::TwoLargeFour, "2 大 4 小"),
];

/// 每行显示多少个缩略图
const PRESETS_PER_ROW: usize = 4;

/// 缩略图的宽高
const THUMBNAIL: (f32, f32) = (64.0, 36.0);

/// 缩略图四周的空白
const THUMBNAIL_PADDING: f32 = 6.0;

/// 窗格的右键菜单, 内容随窗格是否为空而不同
pub(super) fn pane_menu(window: &MainWindow, pane: PaneId, x: f32, y: f32) -> Vec<El> {
    let items = match window.panes.get(pane) {
        Some(live) => live_items(window, pane, live),
        None => empty_items(window, pane),
    };
    let layouts = menu_item("menu/layouts", &icons::LAYOUT, "窗格布局")
        .on_press(move |window: &mut MainWindow| window.overlay = Some(Overlay::Layouts { x, y }));
    let items = items
        .into_iter()
        .chain([menu_separator()])
        .chain(directions(window, pane))
        .chain([menu_separator(), layouts]);

    at_point("menu", x, y, menu_panel("窗格", items))
}

/// 有直播的窗格的菜单项
fn live_items(window: &MainWindow, pane: PaneId, live: &Live) -> Vec<El> {
    let solo = if window.panes.solo() == Some(pane) {
        "还原窗格"
    } else {
        "独占整个窗口"
    };
    let (mute_icon, mute) = if live.volume() == 0 {
        (&icons::VOLUME, "取消静音")
    } else {
        (&icons::VOLUME_OFF, "静音")
    };

    vec![
        action("menu/solo", &icons::EXPAND, solo, move |window| {
            window.panes.toggle_solo(pane);
        }),
        action("menu/refresh", &icons::REFRESH, "刷新", move |window| {
            window.with_live(pane, Live::refresh);
        }),
        action("menu/mute", mute_icon, mute, move |window| {
            window.with_live(pane, |live, _| live.toggle_muted());
        }),
        action(
            "menu/replace",
            &icons::SEARCH,
            "换一个播放",
            move |window| {
                window.open_search(Purpose::Replace(pane));
            },
        ),
        action("menu/take", &icons::CLOSE, "移出窗格", move |window| {
            window.remember_settings();
            window.panes.take(pane);
        }),
    ]
}

/// 空窗格的菜单项
fn empty_items(window: &MainWindow, pane: PaneId) -> Vec<El> {
    let remove = action("menu/remove", &icons::CLOSE, "删除窗格", move |window| {
        if let Err(error) = window.panes.remove(pane) {
            tracing::warn!("删除窗格失败：{error}");
        }
    });

    vec![
        action("menu/add", &icons::PLUS, "添加直播", move |window| {
            window.open_search(Purpose::Add(Some(pane)));
        }),
        disabled(remove, !window.panes.can_remove(pane)),
    ]
}

/// 添加窗格和扩大窗格的方向按钮, 做不到的方向不可用
fn directions(window: &MainWindow, pane: PaneId) -> [El; 2] {
    // 独占时看不到其他窗格, 改布局会让人摸不着头脑
    let is_solo = window.panes.solo().is_some();
    let is_full = window.panes.layout().panes().len() >= MAX_PANES;

    [
        menu_directions(
            "menu/split",
            "添加窗格",
            |_| !is_solo && !is_full,
            move |window: &mut MainWindow, side| {
                window.close_overlay();
                if let Err(error) = window.panes.split(pane, layout_side(side)) {
                    tracing::warn!("添加窗格失败：{error}");
                }
            },
        ),
        menu_directions(
            "menu/grow",
            "扩大窗格",
            |side| !is_solo && window.panes.can_grow(pane, layout_side(side)),
            move |window: &mut MainWindow, side| {
                window.close_overlay();
                if let Err(error) = window.panes.grow(pane, layout_side(side)) {
                    tracing::warn!("扩大窗格失败：{error}");
                }
            },
        ),
    ]
}

/// 执行后关闭菜单的一行
///
/// 先关闭再执行, 操作可以打开别的界面
fn action(
    key: &str,
    glyph: &'static rune::Icon,
    label: &str,
    run: impl Fn(&mut MainWindow) + 'static,
) -> El {
    menu_item(key, glyph, label).on_press(move |window: &mut MainWindow| {
        window.close_overlay();
        run(window);
    })
}

/// 预设布局的缩略图, 选了立即生效但不关闭
pub(super) fn layouts(x: f32, y: f32) -> Vec<El> {
    let rows = PRESETS.chunks(PRESETS_PER_ROW).map(|presets| {
        row().children(
            presets
                .iter()
                .map(|(preset, label)| thumbnail(*preset, label)),
        )
    });

    at_point("layouts", x, y, menu_panel("窗格布局", rows))
}

/// 一种布局的缩略图, 按实际比例画出每个窗格
fn thumbnail(preset: Preset, label: &str) -> El {
    let layout = Layout::preset(preset);
    let cells = layout.panes().iter().filter_map(|pane| {
        let rect = layout.rect(pane.id())?;
        let (width, height) = THUMBNAIL;

        Some(
            el().absolute(
                THUMBNAIL_PADDING + rect.x * width,
                THUMBNAIL_PADDING + rect.y * height,
            )
            .size(rect.width * width - 2.0, rect.height * height - 2.0)
            .radius(1.0)
            .fill(theme::FAINT),
        )
    });

    el().key(format!("layouts/{label}"))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .size(
            THUMBNAIL.0 + THUMBNAIL_PADDING * 2.0,
            THUMBNAIL.1 + THUMBNAIL_PADDING * 2.0,
        )
        .radius(theme::RADIUS)
        .cursor(Cursor::Pointer)
        .hover_fill(theme::HIGHLIGHT)
        .hover_motion(theme::HOVER, theme::HOVER)
        .on_press(move |window: &mut MainWindow| window.apply_preset(preset))
        .children(cells)
}

/// 在窗口里的一个点旁边显示弹层
fn at_point(key: &str, x: f32, y: f32, content: El) -> Vec<El> {
    let anchor = el().key(ANCHOR).absolute(x, y).size(1.0, 1.0);
    let popover = popover(
        key,
        ANCHOR,
        rune::Side::Bottom,
        Align::Start,
        content,
        MainWindow::close_overlay,
    );

    vec![anchor, popover]
}

/// 把 Rune 的方向转成布局的方向
fn layout_side(side: rune::Side) -> Side {
    match side {
        rune::Side::Left => Side::Left,
        rune::Side::Right => Side::Right,
        rune::Side::Top => Side::Up,
        rune::Side::Bottom => Side::Down,
    }
}
