use blm_layout::{Layout, MAX_PANES, PaneId, Preset, Rect, Side};
use blm_ui::{
    disabled, icons, menu_directions, menu_item, menu_panel, menu_separator, popover, pressable,
    selected, theme,
};
use rune::{Align, Color, El, col, el, row};

use super::search::Purpose;
use super::{MainWindow, Overlay};
use crate::live::Live;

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

/// 缩略图里画面的宽高
const THUMBNAIL: (f32, f32) = (96.0, 54.0);

/// 缩略图四周的空白
const THUMBNAIL_PADDING: f32 = 8.0;

/// 缩略图之间的距离
const THUMBNAIL_GAP: f32 = 4.0;

/// 缩略图里窗格之间的缝
const CELL_GAP: f32 = 3.0;

/// 缩略图里窗格的圆角, 和缩略图的圆角同心
const CELL_RADIUS: f32 = theme::RADIUS - THUMBNAIL_PADDING;

/// 比较窗格位置时允许的误差, 位置是占整个布局的比例
const TOLERANCE: f32 = 0.001;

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

impl MainWindow {
    /// 打开选择布局的弹层, `at` 见 [`Overlay::Layouts`]
    pub(super) fn open_layouts(&mut self, at: Option<(f32, f32)>) {
        self.flyout.close();
        self.overlay = Some(Overlay::Layouts { at });
    }
}

/// 选择窗格布局的弹层, 选了立即生效但不关闭, 方便对比
///
/// 用弹层而不是模态框: 模态框会遮住窗格, 看不到布局的变化.
/// 现在的布局正好是某个预设时, 标出那一个
pub(super) fn layouts(window: &MainWindow, at: Option<(f32, f32)>) -> Vec<El> {
    let current = window.panes.layout();
    let rows = PRESETS.chunks(PRESETS_PER_ROW).map(|presets| {
        row()
            .gap(THUMBNAIL_GAP)
            .children(presets.iter().map(|(preset, label)| {
                selected(thumbnail(*preset, label), is_preset(current, *preset))
            }))
    });
    let content = col().gap(THUMBNAIL_GAP).children(rows);

    match at {
        Some((x, y)) => at_point("layouts", x, y, content),
        None => vec![popover(
            "layouts",
            "caption/layout",
            rune::Side::Bottom,
            Align::Center,
            content,
            MainWindow::close_overlay,
        )],
    }
}

/// 一种布局的缩略图, 按实际比例画出每个窗格
///
/// 窗格之间留出同样宽的缝, 最外圈的窗格和缩略图边缘的距离四边相同
fn thumbnail(preset: Preset, label: &str) -> El {
    let layout = Layout::preset(preset);
    let (width, height) = THUMBNAIL;
    let cells = layout.panes().iter().filter_map(|pane| {
        let rect = layout.rect(pane.id())?;
        // 每个窗格四边各缩进半条缝, 画面边缘也缩进半条, 外圈就和内部的缝一致
        let x = rect.x * (width + CELL_GAP);
        let y = rect.y * (height + CELL_GAP);

        Some(
            el().absolute(x, y)
                .size(
                    rect.width * (width + CELL_GAP) - CELL_GAP,
                    rect.height * (height + CELL_GAP) - CELL_GAP,
                )
                .radius(CELL_RADIUS)
                .continuous_corners()
                .fill(theme::FAINT),
        )
    });
    // 窗格放在单独一层里: 外面的边框会占位置, 直接放会让四边距离不一样
    let picture = el().size(width, height).children(cells);

    pressable(row(), format!("layouts/{label}"), label)
        .help(label)
        .padding(THUMBNAIL_PADDING)
        .radius(theme::RADIUS)
        .border(1.0, Color::TRANSPARENT)
        .hover_border(theme::HOVER_RIM)
        .hover_fill(theme::HOVER_FILL)
        .on_press(move |window: &mut MainWindow| window.apply_preset(preset))
        .child(picture)
}

/// 布局里窗格的位置和预设完全一样, 不管窗格的标识和顺序
fn is_preset(layout: &Layout, preset: Preset) -> bool {
    let current = rects(layout);
    let expected = rects(&Layout::preset(preset));

    current.len() == expected.len()
        && expected
            .iter()
            .all(|rect| current.iter().any(|other| is_same_rect(*rect, *other)))
}

/// 布局里所有窗格的位置
fn rects(layout: &Layout) -> Vec<Rect> {
    layout
        .panes()
        .iter()
        .filter_map(|pane| layout.rect(pane.id()))
        .collect()
}

/// 两个位置在误差以内相同, 位置是计算出来的小数, 不能直接比较
fn is_same_rect(first: Rect, second: Rect) -> bool {
    [
        first.x - second.x,
        first.y - second.y,
        first.width - second.width,
        first.height - second.height,
    ]
    .iter()
    .all(|difference| difference.abs() < TOLERANCE)
}

/// 在窗口里的一个点旁边显示弹层
///
/// 位置和 `key` 都算进标识: 在别处再打开时是新的弹层, 在原地弹出,
/// 而不是从上一个位置滑过去或者从上一个大小变过去
fn at_point(key: &str, x: f32, y: f32, content: El) -> Vec<El> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_matches_its_own_layout() {
        assert!(is_preset(&Layout::preset(Preset::Six), Preset::Six));
    }

    #[test]
    fn preset_does_not_match_another_layout() {
        assert!(!is_preset(&Layout::preset(Preset::Four), Preset::Six));
    }

    #[test]
    fn layout_with_a_split_pane_no_longer_matches() {
        let mut layout = Layout::preset(Preset::Four);
        let pane = layout.panes()[0].id();
        layout.split(pane, Side::Right).unwrap();
        assert!(!is_preset(&layout, Preset::Four));
    }
}
