use blm_layout::{MAX_PANES, PaneId, Side};
use blm_ui::{disabled, icons, menu_directions, menu_item, menu_panel, menu_separator, popover};
use rune::{Align, El, Tx, el};

use super::MainWindow;
use super::search::Purpose;
use crate::live::Live;

/// 窗格的右键菜单, 内容随窗格是否为空而不同
pub(super) fn pane_menu(window: &MainWindow, pane: PaneId, x: f32, y: f32) -> Vec<El> {
    let items = match window.panes.get(pane) {
        Some(live) => live_items(window, pane, live),
        None => empty_items(window, pane),
    };
    let layouts = menu_item("menu/layouts", &icons::LAYOUT, "窗格布局")
        .on_press(move |window: &mut MainWindow| window.open_layouts(Some((x, y))));
    let items = items
        .into_iter()
        .chain([menu_separator()])
        .chain(directions(window, pane))
        .chain([menu_separator(), layouts]);

    let key = format!("menu/{pane:?}");

    at_point(&key, x, y, menu_panel("窗格", items))
}

/// 有直播的窗格的菜单项
fn live_items(window: &MainWindow, pane: PaneId, live: &Live) -> Vec<El> {
    let live_id = live.id;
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
        menu_item("menu/popout", &icons::EXTERNAL, "独立窗口").on_press_tx(
            move |window: &mut MainWindow, tx: &mut Tx| {
                window.close_overlay();
                window.pop_out(pane, tx);
            },
        ),
        action("menu/refresh", &icons::REFRESH, "刷新", move |window| {
            window.with_live(live_id, Live::refresh);
        }),
        action("menu/mute", mute_icon, mute, move |window| {
            window.with_live(live_id, |live, _| live.toggle_muted());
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
        remove_item(window, pane),
    ]
}

/// 删除窗格, 里面有直播时停止播放
fn remove_item(window: &MainWindow, pane: PaneId) -> El {
    let remove = action("menu/remove", &icons::TRASH, "删除窗格", move |window| {
        window.remember_settings();
        // 返回的直播在这里丢弃, 播放随之停止
        if let Err(error) = window.panes.remove(pane) {
            tracing::warn!("删除窗格失败：{error}");
        }
    });

    disabled(remove, !window.panes.can_remove(pane))
}

/// 空窗格的菜单项
fn empty_items(window: &MainWindow, pane: PaneId) -> Vec<El> {
    vec![
        action("menu/add", &icons::PLUS, "添加直播", move |window| {
            window.open_search(Purpose::Add(Some(pane)));
        }),
        remove_item(window, pane),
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

/// 在窗口里的一个点旁边显示弹层
///
/// 位置和 `key` 都算进标识: 在别处再打开时是新的弹层, 在原地弹出,
/// 而不是从上一个位置滑过去或者从上一个大小变过去
pub(super) fn at_point(key: &str, x: f32, y: f32, content: El) -> Vec<El> {
    let key = format!("{key}@{x:.0},{y:.0}");
    let anchor_key = format!("{key}/anchor");
    let anchor = el().key(anchor_key.as_str()).absolute(x, y).size(1.0, 1.0);
    let popover = popover(
        key,
        anchor_key,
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
