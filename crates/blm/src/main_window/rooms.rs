//! 直播间页: 添加过的直播间排成卡片, 可以播放, 刷新和删除
//!
//! 盖在窗格页上面, 窗格里的直播照常播放

use blm_api::Room;
use blm_ui::{Glass, glass, icon_button, icons, live_indicator, pressable, theme};
use rune::{Color, El, ScrollSpec, SurfaceFit, Tx, col, el, icon, row, spacer, text};

use super::search::Purpose;
use super::{MainWindow, caption};
use crate::pictures::Shape;
use crate::saved::SavedRoom;

/// 卡片最窄多少, 按它决定每行放几张
///
/// 最窄的窗口 (480) 也要放下两列
const CARD_MIN_WIDTH: f32 = 200.0;

/// 卡片之间的距离, 和顶部胶囊之间的一样
const GAP: f32 = caption::MARGIN;

/// 封面的高宽比, 和 B 站封面一样是 16:9
const COVER_RATIO: f32 = 9.0 / 16.0;

/// 没开播时封面的不透明度
const OFFLINE_OPACITY: f32 = 0.45;

/// 头像的大小
const AVATAR: f32 = 32.0;

/// 没有封面时放在封面中间的头像的大小
const PLACEHOLDER_AVATAR: f32 = 56.0;

/// 底部名字区域上方渐变的高度
const INFO_FADE: f32 = 28.0;

/// 底部压暗的程度
const INFO_SHADE: f32 = 0.75;

/// 封面角上标签的高度, 用来算圆角
const BADGE_HEIGHT: f32 = 22.0;

/// 标签和封面边缘的距离
const BADGE_INSET: f32 = 8.0;

/// 未开播标签前面圆点的大小
const OFFLINE_DOT: f32 = 6.0;

/// 播放中标签前面图标的大小
const PLAYING_ICON: f32 = 10.0;

/// 删除按钮的大小
const REMOVE_SIZE: f32 = 26.0;

/// 删除按钮里图标的大小
const REMOVE_ICON: f32 = 14.0;

/// 窗口大小停下来这么久以后才换列数, 换的时候卡片滑到新位置
///
/// Rune 在拖动窗口期间让布局直接跟手, 不播动画, 所以等停下来再换
const REFLOW_DELAY: f64 = 0.15;

/// 直播间页每行放几张卡片, 窗口大小停下来以后才跟着变
#[derive(Default)]
pub(super) struct Reflow {
    /// 正在用的列数, 还没排过时为 0
    columns: usize,

    /// 想换成的列数和窗口最近一次变大小的时间, 秒
    pending: Option<(usize, f64)>,
}

impl Reflow {
    /// 按窗口宽度算出的列数和正在用的不同时, 记下来等一会再换
    ///
    /// 第一次直接用, 不等; 要等时返回到什么时候检查
    fn request(&mut self, columns: usize, seconds: f64) -> Option<f64> {
        if self.columns == 0 {
            self.columns = columns;
            return None;
        }
        if columns == self.columns {
            self.pending = None;
            return None;
        }
        // 窗口还在变大小时从最近一次变化重新计时, 停下来以后才换
        self.pending = Some((columns, seconds));

        Some(seconds + REFLOW_DELAY)
    }

    /// 到时间就换列数, 换了返回 `true`
    pub(super) fn poll(&mut self, seconds: f64) -> bool {
        let Some((columns, since)) = self.pending else {
            return false;
        };
        if seconds < since + REFLOW_DELAY {
            return false;
        }

        self.columns = columns;
        self.pending = None;

        true
    }
}

/// 窗口里的哪一页
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Page {
    /// 直播窗格
    #[default]
    Panes,

    /// 添加过的直播间
    Rooms,
}

impl MainWindow {
    /// 换到另一页
    pub(super) fn show_page(&mut self, page: Page) {
        self.close_overlay();
        self.flyout.close();
        self.page = page;

        if page != Page::Rooms {
            return;
        }

        // 在别的页时窗口可能变过大小, 进来时直接按现在的宽度排, 不播换列的动画
        self.reflow = Reflow::default();

        // 打开时顺便更新开播状态, 刚查过时不再请求
        self.refresh_stale_rooms();
        self.request_covers();
    }

    /// 下载所有直播间的封面, 已经有的不重复下载
    pub(super) fn request_covers(&mut self) {
        let urls: Vec<_> = self
            .library
            .rooms()
            .iter()
            .map(|saved| saved.room.cover_url.clone())
            .collect();
        for url in &urls {
            self.request_shaped(url, Shape::Cover);
        }
    }

    /// 在窗格里播放, 然后回到窗格页
    fn play_from_rooms(&mut self, room_id: u64, tx: &mut Tx) {
        self.show_page(Page::Panes);
        self.play(room_id, Purpose::Add(None), tx);
    }

    /// 从列表里删掉直播间, 正在播放的不受影响
    pub(super) fn remove_room(&mut self, room_id: u64, tx: &mut Tx) {
        let name = self
            .library
            .find(room_id)
            .map(|room| room.name.clone())
            .unwrap_or_default();
        self.library.remove(room_id);
        self.show_notice(format!("已删除 {name}"), tx);
    }
}

/// 直播间页, 没有打开时为空
pub(super) fn view(window: &MainWindow) -> Option<El> {
    if window.page != Page::Rooms {
        return None;
    }

    // 卡片的左右边缘和顶部胶囊对齐
    let content_width = (window.size.0 - caption::MARGIN * 2.0).max(0.0);
    let wanted = Grid::new(content_width).columns;
    let columns = match window.reflow.columns {
        0 => wanted,
        columns => columns,
    };
    let grid = Grid::with_columns(content_width, columns);
    let rooms = sorted(window.library.rooms());
    let body: El = if rooms.is_empty() {
        empty_view()
    } else {
        // 卡片按位置摆放而不是分行, 换列数时每张都能从原来的位置滑过去
        let card_height = grid.card_width * COVER_RATIO;
        let rows = rooms.len().div_ceil(grid.columns);
        let cards = rooms.iter().enumerate().map(|(index, room)| {
            let column = index % grid.columns;
            let row = index / grid.columns;
            card(window, room, grid.card_width).absolute(
                column as f32 * (grid.card_width + GAP),
                row as f32 * (card_height + GAP),
            )
        });
        let height = rows as f32 * (card_height + GAP) - GAP;

        col()
            .key("rooms/grid")
            .w_full()
            .min_h(0.0)
            .grow(1.0)
            .scroll(ScrollSpec::default())
            .on_layout_tx(move |window: &mut MainWindow, _, tx| {
                if let Some(due) = window.reflow.request(wanted, tx.clock()) {
                    tx.wake_at(due);
                }
            })
            .child(el().key("rooms/cards").w_full().h(height).children(cards))
    };

    // 铺满窗口并接住点击, 不让下面的窗格响应
    Some(
        col()
            .key("rooms")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(theme::BACKGROUND)
            .pt(caption::REVEAL_HEIGHT)
            .px(caption::MARGIN)
            .pb(caption::MARGIN)
            .on_press(|_: &mut MainWindow| {})
            .child(body)
            // 和窗格页一样, 按住顶部空白可以拖动窗口
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), None)
                    .h(caption::REVEAL_HEIGHT)
                    .window_drag(),
            ),
    )
}

/// 卡片怎么排: 每行几张, 每张多宽
#[derive(Debug, PartialEq)]
struct Grid {
    /// 每行几张卡片, 至少一张
    columns: usize,

    /// 卡片的宽度, 正好铺满一行
    card_width: f32,
}

impl Grid {
    /// 在卡片不比 [`CARD_MIN_WIDTH`] 窄的前提下, 宽 `width` 的区域放尽量多列
    fn new(width: f32) -> Self {
        let mut columns = 1;
        while width_of(columns + 1) <= width {
            columns += 1;
        }

        Self::with_columns(width, columns)
    }

    /// 宽 `width` 的区域放 `columns` 列, 卡片正好铺满一行
    fn with_columns(width: f32, columns: usize) -> Self {
        let columns = columns.max(1);
        let gaps = GAP * (columns - 1) as f32;

        Self {
            columns,
            card_width: ((width - gaps) / columns as f32).max(0.0),
        }
    }
}

/// `columns` 张最窄的卡片排成一行有多宽
fn width_of(columns: usize) -> f32 {
    let columns = columns as f32;

    CARD_MIN_WIDTH * columns + GAP * (columns - 1.0)
}

/// 正在直播的在前, 其余按添加的先后
fn sorted(rooms: &[SavedRoom]) -> Vec<&Room> {
    let live = rooms.iter().filter(|saved| saved.room.is_live);
    let offline = rooms.iter().filter(|saved| !saved.room.is_live);

    live.chain(offline).map(|saved| &saved.room).collect()
}

/// 顶部胶囊里这一页的操作: 刷新开播状态, 添加直播间
pub(super) fn actions(window: &MainWindow) -> [El; 2] {
    let is_refreshing = window.rooms_request.is_some();
    let refresh_label = if is_refreshing {
        "正在刷新"
    } else {
        "刷新开播状态"
    };

    let refresh = icon_button("rooms/refresh", &icons::REFRESH, refresh_label)
        .opacity(if is_refreshing { 0.5 } else { 1.0 })
        .on_press(MainWindow::refresh_rooms);
    let add = icon_button("rooms/add", &icons::PLUS, "添加直播间")
        .on_press(|window: &mut MainWindow| window.open_search(Purpose::Add(None)));

    [refresh, add]
}

/// 一张直播间卡片, 和窗格一样以画面为主
///
/// 封面铺满卡片; 左上角是开播状态和是否正在播放, 右上角的删除按钮在悬停时出现;
/// 底部压暗一条, 放头像, 名字和标题. 点卡片在窗格里播放
fn card(window: &MainWindow, room: &Room, width: f32) -> El {
    let room_id = room.id;
    let height = width * COVER_RATIO;
    let is_playing = window.panes.find(|live| live.is_room(room_id)).is_some();

    let label = format!("播放 {}", room.name);
    pressable(el(), format!("rooms/{room_id}"), &label)
        .w(width)
        .h(height)
        .frame_motion(theme::PANE)
        .radius(theme::RADIUS)
        .clip_rounded(theme::RADIUS)
        .fill(theme::CARD)
        .border(1.0, Color::WHITE.alpha(0.06))
        .hover_border(theme::HOVER_RIM)
        .hover_group()
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| {
            window.play_from_rooms(room_id, tx);
        })
        .child(cover(window, room))
        .child(top_bar(room, is_playing))
        .child(info(window, room))
}

/// 封面图片, 没开播的压暗
///
/// 没有封面, 封面还在下载或者下载失败时用头像代替, 卡片不会空着
fn cover(window: &MainWindow, room: &Room) -> El {
    let picture = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden();
    let picture = match window
        .pictures
        .as_ref()
        .and_then(|pictures| pictures.get(&room.cover_url))
    {
        Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fill),
        // 头像放在上半部分, 不和底部的名字重叠
        None => col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .a11y_hidden()
            .items_center()
            .pt(BADGE_INSET * 2.0 + BADGE_HEIGHT)
            .child(window.avatar(room, PLACEHOLDER_AVATAR)),
    };

    picture.opacity(if room.is_live { 1.0 } else { OFFLINE_OPACITY })
}

/// 顶部: 左边是开播状态和是否正在播放, 右边是悬停时出现的删除按钮
fn top_bar(room: &Room, is_playing: bool) -> El {
    let room_id = room.id;

    // 三种标签都是同样的玻璃, 靠前面的标记和颜色区分
    let status = if room.is_live {
        badge(live_indicator(theme::LIVE), "直播中", theme::FOREGROUND)
    } else {
        let dot = el()
            .size(OFFLINE_DOT, OFFLINE_DOT)
            .radius(OFFLINE_DOT / 2.0)
            .fill(theme::FAINT);
        badge(dot, "未开播", theme::MUTED)
    };
    let playing = is_playing.then(|| {
        let mark = icon(&icons::PLAY, PLAYING_ICON).color(theme::PLAYING);
        badge(mark, "播放中", theme::PLAYING)
    });

    let remove = pressable(row(), format!("rooms/{room_id}/remove"), "删除")
        .help("删除")
        .size(REMOVE_SIZE, REMOVE_SIZE)
        .radius(REMOVE_SIZE / 2.0);
    let remove = glass(remove, Glass::Thin)
        .hover_fill(theme::CLOSE)
        .group_opacity(0.0, 1.0)
        .hover_motion(theme::ENTER, theme::EXIT)
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| {
            window.remove_room(room_id, tx);
        })
        .child(icon(&icons::TRASH, REMOVE_ICON).color(theme::FOREGROUND));

    row()
        .pin(
            Some(BADGE_INSET),
            Some(BADGE_INSET),
            Some(BADGE_INSET),
            None,
        )
        .items_start()
        .gap(6.0)
        .child(status)
        .children(playing)
        .child(spacer())
        .child(remove)
}

/// 底部的头像, 名字和标题, 下面压暗, 亮的封面上也看得清
fn info(window: &MainWindow, room: &Room) -> El {
    let names = col()
        .min_w(0.0)
        .shrink()
        .gap(2.0)
        .child(
            text(room.name.as_str())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .truncate()
                .min_w(0.0),
        )
        .child(
            text(room.title.as_str())
                .font(theme::TEXT_SMALL)
                .color(theme::FOCUS)
                .truncate()
                .min_w(0.0),
        );

    row()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .items_center()
        .gap(10.0)
        .px(12.0)
        .pt(INFO_FADE)
        .pb(10.0)
        .gradient(Color::TRANSPARENT, Color::BLACK.alpha(INFO_SHADE))
        .child(window.avatar(room, AVATAR))
        .child(names)
}

/// 封面角上的小标签: 柔光玻璃, 前面一个标记, 后面是文字
fn badge(mark: El, label: &str, color: Color) -> El {
    let content = row()
        .h(BADGE_HEIGHT)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(BADGE_HEIGHT / 2.0)
        .child(mark)
        .child(text(label).font(theme::TEXT_SMALL).color(color).nowrap());

    glass(content, Glass::Thin)
}

/// 还没有添加过直播间
fn empty_view() -> El {
    col()
        .key("rooms/empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(6.0)
        .child(
            text("还没有添加直播间")
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND),
        )
        .child(
            text("点右上角的 + 或按 Ctrl+K 搜索添加")
                .font(theme::TEXT)
                .color(theme::MUTED),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::room;
    use crate::live::LiveSettings;

    /// 开播状态为 `is_live` 的直播间
    fn saved(id: u64, is_live: bool) -> SavedRoom {
        SavedRoom {
            room: Room {
                is_live,
                ..room(id, "甲")
            },
            settings: LiveSettings::default(),
        }
    }

    #[test]
    fn narrowest_window_gets_two_columns() {
        let content = 480.0 - caption::MARGIN * 2.0;
        assert_eq!(Grid::new(content).columns, 2);
    }

    #[test]
    fn narrow_area_still_gets_one_column() {
        assert_eq!(Grid::new(100.0).columns, 1);
    }

    #[test]
    fn columns_are_added_while_cards_stay_wide_enough() {
        assert_eq!(Grid::new(width_of(3) + 1.0).columns, 3);
    }

    #[test]
    fn cards_fill_the_row() {
        let grid = Grid::new(1000.0);
        let used = grid.card_width * grid.columns as f32 + GAP * (grid.columns - 1) as f32;
        assert!((used - 1000.0).abs() < 0.01);
    }

    #[test]
    fn first_columns_apply_at_once() {
        let mut reflow = Reflow::default();
        reflow.request(3, 0.0);
        assert_eq!(reflow.columns, 3);
    }

    #[test]
    fn new_columns_wait_for_the_window_to_settle() {
        let mut reflow = Reflow::default();
        reflow.request(3, 0.0);
        reflow.request(4, 1.0);
        assert!(!reflow.poll(1.0 + REFLOW_DELAY / 2.0));
    }

    #[test]
    fn new_columns_apply_after_the_delay() {
        let mut reflow = Reflow::default();
        reflow.request(3, 0.0);
        reflow.request(4, 1.0);
        reflow.poll(1.0 + REFLOW_DELAY);
        assert_eq!(reflow.columns, 4);
    }

    #[test]
    fn returning_to_the_current_columns_cancels_the_change() {
        let mut reflow = Reflow::default();
        reflow.request(3, 0.0);
        reflow.request(4, 1.0);
        reflow.request(3, 1.05);
        assert!(!reflow.poll(2.0));
    }

    #[test]
    fn live_rooms_come_first() {
        let rooms = [saved(1, false), saved(2, true), saved(3, false)];
        let ids: Vec<_> = sorted(&rooms).iter().map(|room| room.id).collect();
        assert_eq!(ids, [2, 1, 3]);
    }
}
