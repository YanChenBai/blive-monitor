//! 选择窗格布局的弹层: 内置的几种, 加上自己保存的布局

use blm_layout::{Layout, Preset, Rect};
use blm_ui::{icons, popover, pressable, selected, theme};
use rune::{Align, Color, El, IntoMemoKey, ScrollSpec, col, el, row, text};

use super::menus::at_point;
use super::{MainWindow, Overlay, caption};
use crate::saved::SavedLayout;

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

/// 最多保存多少个自己的布局, 再多就要翻找, 不如删掉不用的
const MAX_SAVED: usize = 8;

/// 每行最多显示多少个缩略图, 窗口窄时减少
const MAX_COLUMNS: usize = 4;

/// 缩略图里画面的宽高
const THUMBNAIL: (f32, f32) = (96.0, 54.0);

/// 缩略图四周的空白
const THUMBNAIL_PADDING: f32 = 8.0;

/// 缩略图外面一圈悬停时显示的边框
const THUMBNAIL_BORDER: f32 = 1.0;

/// 缩略图之间的距离
const THUMBNAIL_GAP: f32 = 4.0;

/// 缩略图里窗格之间的缝
const CELL_GAP: f32 = 3.0;

/// 缩略图里窗格的圆角, 和缩略图的圆角同心
const CELL_RADIUS: f32 = theme::RADIUS - THUMBNAIL_PADDING;

/// 缩略图里窗格的颜色: 弹层下面是直播画面, 太暗的灰色会和画面混在一起
const CELL: Color = Color {
    a: 0.55,
    ..theme::FOREGROUND
};

/// 保存的布局右上角删除按钮的大小
const REMOVE_SIZE: f32 = 18.0;

/// 删除按钮里叉号的大小
const REMOVE_ICON: f32 = 11.0;

/// 删除按钮和缩略图边缘的距离
const REMOVE_INSET: f32 = 3.0;

/// 删除按钮的底色, 压在浅色的窗格上也看得清
const REMOVE_FILL: Color = Color {
    a: 0.7,
    ..Color::BLACK
};

/// 弹层和窗口边缘至少留出的距离
const WINDOW_MARGIN: f32 = 8.0;

/// 弹层最高占窗口高度的比例, 更多的内容在弹层里滚动
const MAX_HEIGHT_RATIO: f32 = 0.75;

/// 比较窗格位置时允许的误差, 位置是占整个布局的比例
const TOLERANCE: f32 = 0.001;

impl MainWindow {
    /// 打开选择布局的弹层, `at` 见 [`Overlay::Layouts`]
    pub(super) fn open_layouts(&mut self, at: Option<(f32, f32)>) {
        self.flyout.close();
        self.overlay = Some(Overlay::Layouts { at });
    }

    /// 把现在的布局存下来; 已经有一样的, 或者存满了时不存
    pub(super) fn save_layout(&mut self) {
        let current = self.panes.layout();
        if !can_save(current, &self.saved_layouts) {
            return;
        }

        let id = self
            .saved_layouts
            .iter()
            .map(|saved| saved.id + 1)
            .max()
            .unwrap_or(0);
        let layout = current.clone();
        self.saved_layouts.push(SavedLayout { id, layout });
    }

    /// 删掉保存的布局, 不影响正在用的
    pub(super) fn remove_layout(&mut self, id: u32) {
        self.saved_layouts.retain(|saved| saved.id != id);
    }
}

/// 选择窗格布局的弹层, 选了立即生效但不关闭, 方便对比
///
/// 用弹层而不是模态框: 模态框会遮住窗格, 看不到布局的变化.
/// 现在的布局正好是某一个时, 标出那一个
pub(super) fn layouts(window: &MainWindow, at: Option<(f32, f32)>) -> Vec<El> {
    let current = window.panes.layout();
    let columns = columns(window.size.0);

    let presets = PRESETS.iter().map(|(preset, label)| {
        let preset = *preset;
        let layout = Layout::preset(preset);
        let tile = thumbnail(&layout, format!("layouts/{label}"), label)
            .on_press(move |window: &mut MainWindow| window.apply_layout(Layout::preset(preset)));

        selected(tile, is_same(current, &layout))
    });
    let saved = window
        .saved_layouts
        .iter()
        .map(|saved| selected(saved_tile(saved), is_same(current, &saved.layout)));
    let add = can_save(current, &window.saved_layouts).then(add_tile);
    let mine: Vec<_> = saved.chain(add).collect();

    let content = col()
        .gap(THUMBNAIL_GAP)
        .max_h(window.size.1 * MAX_HEIGHT_RATIO)
        .scroll(ScrollSpec::default())
        .children(grid(presets.collect(), columns));
    let content = if mine.is_empty() {
        content
    } else {
        content
            .child(heading("我的布局"))
            .children(grid(mine, columns))
    };

    match at {
        Some((x, y)) => at_point("layouts", x, y, content),
        None => vec![popover(
            "layouts",
            caption::LAYOUT_KEY,
            rune::Side::Bottom,
            Align::Center,
            content,
            MainWindow::close_overlay,
        )],
    }
}

/// 窗口宽 `window_width` 时每行放几个缩略图, 弹层不超出窗口
fn columns(window_width: f32) -> usize {
    let tile = THUMBNAIL.0 + (THUMBNAIL_PADDING + THUMBNAIL_BORDER) * 2.0;
    let available = window_width - (WINDOW_MARGIN + theme::POPOVER_PADDING) * 2.0;
    let fitting = ((available + THUMBNAIL_GAP) / (tile + THUMBNAIL_GAP)).floor();

    // 浮点转整数会截断并把负数变成 0, 正是这里要的
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "上面已经取整, 负数按 0 算"
    )]
    let fitting = fitting as usize;

    fitting.clamp(1, MAX_COLUMNS)
}

/// 把缩略图按每行 `columns` 个排成几行
fn grid(tiles: Vec<El>, columns: usize) -> Vec<El> {
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let line = tiles.by_ref().take(columns);
        rows.push(row().gap(THUMBNAIL_GAP).children(line));
    }

    rows
}

/// 两组缩略图之间的小标题
fn heading(name: &str) -> El {
    text(name)
        .font(theme::TEXT_SMALL)
        .color(theme::MUTED)
        .px(THUMBNAIL_PADDING)
        .pt(THUMBNAIL_PADDING)
}

/// 保存的布局, 悬停时右上角出现删除按钮
fn saved_tile(saved: &SavedLayout) -> El {
    let id = saved.id;
    let label = format!("我的布局 {}", id + 1);

    // 缩略图很小, 普通的图标按钮会盖住大半, 所以用一个小圆点放在右上角
    let remove = pressable(row(), format!("layouts/saved/{id}/remove"), "删除")
        .help("删除")
        .size(REMOVE_SIZE, REMOVE_SIZE)
        .radius(REMOVE_SIZE / 2.0)
        .fill(REMOVE_FILL)
        .hover_fill(theme::CLOSE)
        .pin(None, Some(REMOVE_INSET), Some(REMOVE_INSET), None)
        .group_opacity(0.0, 1.0)
        .hover_motion(theme::ENTER, theme::EXIT)
        .on_press(move |window: &mut MainWindow| window.remove_layout(id))
        .child(rune::icon(&icons::TRASH, REMOVE_ICON).color(theme::FOREGROUND));

    let layout = saved.layout.clone();
    thumbnail(&saved.layout, format!("layouts/saved/{id}"), &label)
        .hover_group()
        .on_press(move |window: &mut MainWindow| window.apply_layout(layout.clone()))
        .child(remove)
}

/// 把现在的布局存下来的按钮, 和缩略图一样大
fn add_tile() -> El {
    let (width, height) = THUMBNAIL;
    let plus = el()
        .size(width, height)
        .radius(CELL_RADIUS)
        .border(1.0, Color { a: 0.3, ..CELL })
        .center()
        .child(rune::icon(&icons::PLUS, theme::ICON).color(theme::MUTED));

    tile(row(), "layouts/save", "保存现在的布局")
        .on_press(MainWindow::save_layout)
        .child(plus)
}

/// 一种布局的缩略图, 按实际比例画出每个窗格
///
/// 窗格之间留出同样宽的缝, 最外圈的窗格和缩略图边缘的距离四边相同
fn thumbnail(layout: &Layout, key: String, label: &str) -> El {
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
                .fill(CELL),
        )
    });
    // 窗格放在单独一层里: 外面的边框会占位置, 直接放会让四边距离不一样
    let picture = el().size(width, height).children(cells);

    tile(row(), key, label).child(picture)
}

/// 缩略图外面可以点的一格
fn tile(element: El, key: impl IntoMemoKey, label: &str) -> El {
    pressable(element, key, label)
        .help(label)
        .padding(THUMBNAIL_PADDING)
        .radius(theme::RADIUS)
        .border(THUMBNAIL_BORDER, Color::TRANSPARENT)
        .hover_border(theme::HOVER_RIM)
        .hover_fill(theme::HOVER_FILL)
}

/// 还没存过这个布局, 并且没存满
fn can_save(current: &Layout, saved: &[SavedLayout]) -> bool {
    let is_preset = PRESETS
        .iter()
        .any(|(preset, _)| is_same(current, &Layout::preset(*preset)));
    let is_saved = saved.iter().any(|saved| is_same(current, &saved.layout));

    saved.len() < MAX_SAVED && !is_preset && !is_saved
}

/// 两个布局里窗格的位置完全一样, 不管窗格的标识和顺序
fn is_same(first: &Layout, second: &Layout) -> bool {
    let first = rects(first);
    let second = rects(second);

    first.len() == second.len()
        && second
            .iter()
            .all(|rect| first.iter().any(|other| is_same_rect(*rect, *other)))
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

#[cfg(test)]
mod tests {
    use blm_layout::Side;

    use super::*;

    /// 把四格的第一个窗格向右切开, 不是任何预设
    fn custom() -> Layout {
        let mut layout = Layout::preset(Preset::Four);
        let pane = layout.panes()[0].id();
        layout.split(pane, Side::Right).unwrap();
        layout
    }

    #[test]
    fn preset_matches_its_own_layout() {
        let layout = Layout::preset(Preset::Six);
        assert!(is_same(&layout, &Layout::preset(Preset::Six)));
    }

    #[test]
    fn preset_does_not_match_another_layout() {
        let layout = Layout::preset(Preset::Four);
        assert!(!is_same(&layout, &Layout::preset(Preset::Six)));
    }

    #[test]
    fn layout_with_a_split_pane_no_longer_matches() {
        assert!(!is_same(&custom(), &Layout::preset(Preset::Four)));
    }

    #[test]
    fn preset_cannot_be_saved() {
        assert!(!can_save(&Layout::preset(Preset::Four), &[]));
    }

    #[test]
    fn custom_layout_can_be_saved() {
        assert!(can_save(&custom(), &[]));
    }

    #[test]
    fn saved_layout_cannot_be_saved_again() {
        let saved = [SavedLayout {
            id: 0,
            layout: custom(),
        }];
        assert!(!can_save(&custom(), &saved));
    }

    #[test]
    fn wide_window_shows_four_columns() {
        assert_eq!(columns(1920.0), MAX_COLUMNS);
    }

    #[test]
    fn narrow_window_shows_fewer_columns() {
        assert_eq!(columns(480.0), 3);
    }

    #[test]
    fn tiny_window_still_shows_one_column() {
        assert_eq!(columns(0.0), 1);
    }
}
