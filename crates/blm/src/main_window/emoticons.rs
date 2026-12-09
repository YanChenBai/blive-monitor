//! 选表情的弹层: 上面是常用和各个表情包的标签, 下面是选中标签里的表情

use blm_api::{ApiError, Emoticon, EmoticonPackage, Message as Danmaku};
use blm_layout::PaneId;
use blm_ui::{disabled, icons, popover, pressable, selected, theme};
use rune::{Align, El, ScrollSpec, Side, SurfaceFit, Tx, col, el, icon, row, text};

use super::composer::{self, EmoticonTab};
use super::{MainWindow, Overlay, pane};
use crate::background::Message;

/// 弹层内容的宽度, 格子的大小按列数分
const WIDTH: f32 = 336.0;

/// 表情区域的高度, 更多时滚动
const GRID_HEIGHT: f32 = 230.0;

/// 图片和格子边缘的距离, 留出悬停的底色
const CELL_PADDING: f32 = 4.0;

/// 文字表情小, 每行放得多
const TEXT_COLUMNS: u8 = 8;

/// 通用表情是宽的文字贴图, 每行少放几个才看得清
const OFFICIAL_COLUMNS: u8 = 4;

/// 其他表情包每行的个数
const COLUMNS: u8 = 6;

/// 通用表情的格子高度和宽度的比例, 图片是横向的, 正方形格子会空出很多
const OFFICIAL_CELL_RATIO: f32 = 0.55;

/// 常用里最多记几个表情, 正好三行
const RECENT_LIMIT: usize = 18;

/// 通用表情标识的开头
const OFFICIAL_PREFIX: &str = "official_";

/// 表情包标签的高度
const TAB_HEIGHT: f32 = 28.0;

/// 标签里封面和图标的大小
const TAB_PICTURE: f32 = 20.0;

/// 标签四周留给阴影的空间
const TAB_SHADOW_ROOM: f32 = 6.0;

impl MainWindow {
    /// 打开窗格的表情弹层, 还没有表情时开始查询
    pub(super) fn open_emoticons(&mut self, pane: PaneId, room_id: u64) {
        let is_from_popover = matches!(self.overlay, Some(Overlay::Composer { .. }));
        self.flyout.close();
        self.overlay = Some(Overlay::Emoticons {
            pane,
            room_id,
            is_from_popover,
        });

        if let Some(packages) = self.composer.emoticons.get(&room_id) {
            let urls = image_urls(packages);
            urls.iter().for_each(|url| self.request_image(url));
            return;
        }
        self.request_emoticons(room_id);
    }

    /// 处理表情的查询结果, 并开始下载图片
    pub(super) fn receive_emoticons(
        &mut self,
        room_id: u64,
        result: Result<Vec<EmoticonPackage>, ApiError>,
        tx: &mut Tx,
    ) {
        self.composer.emoticon_requests.remove(&room_id);

        let packages = match result {
            Ok(packages) => packages,
            Err(error) => {
                if matches!(self.overlay, Some(Overlay::Emoticons { room_id: open, .. }) if open == room_id)
                {
                    self.close_overlay();
                }
                self.show_notice(format!("获取表情失败：{error}"), tx);
                return;
            }
        };

        let urls = image_urls(&packages);
        urls.iter().for_each(|url| self.request_image(url));
        self.composer.emoticons.insert(room_id, packages);
    }

    /// 选了一个表情
    ///
    /// 文字表情写进输入框, 弹层不关, 可以接着选; 图片表情直接发送并关闭弹层
    fn pick_emoticon(&mut self, pane: PaneId, room_id: u64, emoticon: &Emoticon, tx: &mut Tx) {
        remember_recent(&mut self.composer.recent_emoticons, &emoticon.id);

        if emoticon.is_text() {
            self.composer.insert(room_id, &emoticon.name);
            tx.focus(composer::input_key(pane), false);
            return;
        }

        self.close_overlay();
        self.send_danmaku(
            room_id,
            Danmaku::Emoticon {
                id: emoticon.id.clone(),
            },
        );
    }

    /// 在后台查询表情, 正在查时什么也不做
    fn request_emoticons(&mut self, room_id: u64) {
        let Some(services) = &self.services else {
            return;
        };
        if self.composer.emoticon_requests.contains_key(&room_id) {
            return;
        }

        let Some(client) = self.sender_client(room_id) else {
            return;
        };

        let outbox = services.background.outbox();
        let task = services.background.spawn(async move {
            let result = client.emoticons(room_id).await;
            outbox.send(Message::Emoticons(room_id, result));
        });
        self.composer.emoticon_requests.insert(room_id, task);
    }
}

/// 所有表情和表情包封面的图片地址
fn image_urls(packages: &[EmoticonPackage]) -> Vec<String> {
    let covers = packages
        .iter()
        .map(|package| &package.cover_url)
        .filter(|url| !url.is_empty());
    let emoticons = packages
        .iter()
        .flat_map(|package| &package.emoticons)
        .map(|emoticon| &emoticon.image_url);

    covers.chain(emoticons).cloned().collect()
}

/// 表情弹层, 挂在输入框的表情按钮上面
///
/// 和窗格共用悬停状态, 鼠标移到弹层上时控件不消失
pub(super) fn view(window: &MainWindow, pane: PaneId, room_id: u64, is_from_popover: bool) -> El {
    let packages: &[EmoticonPackage] = window
        .composer
        .emoticons
        .get(&room_id)
        .map_or(&[], Vec::as_slice);
    let recent = recent_emoticons(packages, &window.composer.recent_emoticons);
    let has_recent = !recent.is_empty();
    let is_loaded = window.composer.emoticons.contains_key(&room_id);

    let content = match current_tab(packages, has_recent, window.composer.emoticon_tab) {
        Some(tab) => {
            let shown = match tab {
                EmoticonTab::Recent => Shown {
                    key: "emoticons/recent".to_owned(),
                    emoticons: recent,
                    columns: COLUMNS,
                },
                EmoticonTab::Package(index) => shown_package(packages, index),
            };

            col()
                .gap(8.0)
                .child(tabs(window, packages, has_recent, tab))
                .child(grid(window, pane, room_id, &shown))
        }
        None if is_loaded => hint("这个直播间没有可用的表情"),
        None => hint("正在加载表情…"),
    };

    // 窄窗格的表情按钮在输入弹层里, 打开表情时输入弹层已经关上, 改挂在发弹幕按钮上
    let anchor = if is_from_popover {
        composer::compose_button_key(pane)
    } else {
        composer::emoticon_button_key(pane)
    };

    popover(
        format!("emoticons/{pane:?}"),
        anchor,
        Side::Top,
        Align::End,
        content,
        MainWindow::close_overlay,
    )
    .hover_group_shared(pane::hover_group(pane))
}

/// 一个标签下要显示的表情
struct Shown<'a> {
    /// 表情区域的标识, 换标签时滚动位置不共用
    key: String,

    /// 按顺序排列的表情
    emoticons: Vec<&'a Emoticon>,

    /// 每行放几个
    columns: u8,
}

/// 第 `index` 个表情包要显示的表情, 不存在时为空
fn shown_package(packages: &[EmoticonPackage], index: usize) -> Shown<'_> {
    let package = packages.get(index);

    Shown {
        key: format!("emoticons/package/{index}"),
        emoticons: package
            .map(|package| package.emoticons.iter().collect())
            .unwrap_or_default(),
        columns: package.map_or(COLUMNS, columns),
    }
}

/// 把刚发的表情放到常用的最前面, 多出来的去掉
fn remember_recent(recent: &mut Vec<String>, id: &str) {
    recent.retain(|used| used != id);
    recent.insert(0, id.to_owned());
    recent.truncate(RECENT_LIMIT);
}

/// 常用表情里这个直播间也有的, 按最近使用排列
fn recent_emoticons<'a>(packages: &'a [EmoticonPackage], recent: &[String]) -> Vec<&'a Emoticon> {
    recent
        .iter()
        .filter_map(|id| {
            packages
                .iter()
                .flat_map(|package| &package.emoticons)
                .find(|emoticon| emoticon.id == *id)
        })
        .collect()
}

/// 表情包每行放几个: 文字表情 8 个, 通用表情 4 个, 其他 6 个
fn columns(package: &EmoticonPackage) -> u8 {
    let Some(first) = package.emoticons.first() else {
        return COLUMNS;
    };

    if first.is_text() {
        TEXT_COLUMNS
    } else if is_official(first) {
        OFFICIAL_COLUMNS
    } else {
        COLUMNS
    }
}

/// 是不是通用表情
fn is_official(emoticon: &Emoticon) -> bool {
    emoticon.id.starts_with(OFFICIAL_PREFIX)
}

/// 要显示的标签: 选过并且还在的那个; 没选过时有常用就是常用, 否则是第一个表情包
///
/// 空的表情包没有标签, 不会被选中
fn current_tab(
    packages: &[EmoticonPackage],
    has_recent: bool,
    selected: Option<EmoticonTab>,
) -> Option<EmoticonTab> {
    let is_shown = |tab: &EmoticonTab| match *tab {
        EmoticonTab::Recent => has_recent,
        EmoticonTab::Package(index) => packages
            .get(index)
            .is_some_and(|package| !package.emoticons.is_empty()),
    };
    if let Some(tab) = selected.filter(is_shown) {
        return Some(tab);
    }

    if has_recent {
        return Some(EmoticonTab::Recent);
    }
    packages
        .iter()
        .position(|package| !package.emoticons.is_empty())
        .map(EmoticonTab::Package)
}

/// 标签栏: 常用在最前面, 后面是表情包, 一行放不下时横向滚动
fn tabs(
    window: &MainWindow,
    packages: &[EmoticonPackage],
    has_recent: bool,
    current: EmoticonTab,
) -> El {
    let recent = has_recent.then(|| {
        let key = "emoticons/tab/recent".to_owned();
        let face = icon(&icons::RECENT, TAB_PICTURE).color(theme::FOREGROUND);
        tab(key, "常用", face, EmoticonTab::Recent, current)
    });
    let packages = packages
        .iter()
        .enumerate()
        .filter(|(_, package)| !package.emoticons.is_empty())
        .map(|(index, package)| {
            let key = format!("emoticons/tab/{index}");
            let face = tab_face(window, package);
            tab(
                key,
                &package.name,
                face,
                EmoticonTab::Package(index),
                current,
            )
        });

    row()
        .key("emoticons/tabs")
        .w(WIDTH)
        .gap(4.0)
        // 滚动区域会裁掉超出的部分, 留出选中标签阴影的位置
        .padding(TAB_SHADOW_ROOM)
        .scroll_x()
        // 普通鼠标只有竖直滚轮, 不按 Shift 也能横向滚动标签
        .scroll_x_wheel(true)
        .children(recent)
        .children(packages)
}

/// 表情包标签上显示的内容: 有封面时是封面图片, 没有时是名字
fn tab_face(window: &MainWindow, package: &EmoticonPackage) -> El {
    if package.cover_url.is_empty() {
        return text(package.name.as_str())
            .font(theme::TEXT_SMALL)
            .color(theme::FOREGROUND)
            .nowrap();
    }

    let picture = el().size(TAB_PICTURE, TAB_PICTURE).a11y_hidden();
    match window
        .pictures
        .as_ref()
        .and_then(|pictures| pictures.get(&package.cover_url))
    {
        Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fit),
        None => picture.radius(theme::RADIUS).fill(theme::HOVER_FILL),
    }
}

/// 一个标签, 点了换到它; 名字在悬停提示里
fn tab(key: String, name: &str, face: El, tab: EmoticonTab, current: EmoticonTab) -> El {
    let button = pressable(row(), key, name)
        .h(TAB_HEIGHT)
        .min_w(TAB_HEIGHT)
        .px(8.0)
        .center()
        .radius(TAB_HEIGHT / 2.0)
        .hover_fill(theme::HOVER_FILL)
        .help(name)
        .on_press(move |window: &mut MainWindow| window.composer.emoticon_tab = Some(tab))
        .child(face);

    selected(button, tab == current)
}

/// 选中标签里的表情, 高度固定, 换标签时弹层不跳
fn grid(window: &MainWindow, pane: PaneId, room_id: u64, shown: &Shown) -> El {
    let width = WIDTH / f32::from(shown.columns);
    let height = cell_height(shown, width);

    let rows = shown
        .emoticons
        .chunks(usize::from(shown.columns))
        .map(|emoticons| {
            let cells = emoticons
                .iter()
                .map(|emoticon| cell(window, pane, room_id, emoticon, width, height));
            row().children(cells)
        });

    col()
        .key(shown.key.as_str())
        .w(WIDTH)
        .h(GRID_HEIGHT)
        .scroll(ScrollSpec::default())
        .children(rows)
}

/// 格子的高度: 通用表情是横向的, 格子矮一些; 其他是正方形
fn cell_height(shown: &Shown, width: f32) -> f32 {
    let is_official = shown
        .emoticons
        .first()
        .is_some_and(|first| is_official(first));
    if is_official && shown.columns == OFFICIAL_COLUMNS {
        width * OFFICIAL_CELL_RATIO
    } else {
        width
    }
}

/// 一个表情: 文字表情点了写进输入框, 图片表情点了直接发送; 当前账号不能用的变暗
fn cell(
    window: &MainWindow,
    pane: PaneId,
    room_id: u64,
    emoticon: &Emoticon,
    width: f32,
    height: f32,
) -> El {
    let picture = el()
        .size(width - CELL_PADDING * 2.0, height - CELL_PADDING * 2.0)
        .a11y_hidden();
    let picture = match window
        .pictures
        .as_ref()
        .and_then(|pictures| pictures.get(&emoticon.image_url))
    {
        Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fit),
        None => picture.radius(theme::RADIUS).fill(theme::HOVER_FILL),
    };

    let picked = emoticon.clone();
    let help = if emoticon.is_available {
        emoticon.name.clone()
    } else {
        format!("{} (暂时不能使用)", emoticon.name)
    };
    let cell = pressable(row(), format!("emoticons/{}", emoticon.id), &emoticon.name)
        .size(width, height)
        .center()
        .radius(theme::RADIUS)
        .hover_fill(theme::HOVER_FILL)
        .help(help)
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| {
            window.pick_emoticon(pane, room_id, &picked, tx);
        })
        .child(picture);

    disabled(cell, !emoticon.is_available)
}

/// 没有表情可选时的说明
fn hint(message: &str) -> El {
    row()
        .key("emoticons/hint")
        .w(WIDTH)
        .h(GRID_HEIGHT / 2.0)
        .center()
        .child(text(message).font(theme::TEXT).color(theme::MUTED))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 编号为 `id` 的空表情包
    fn package(id: u64) -> EmoticonPackage {
        EmoticonPackage {
            id,
            name: format!("表情包{id}"),
            emoticons: Vec::new(),
            cover_url: String::new(),
        }
    }

    /// 只有一个标识为 `id` 的表情的表情包
    fn package_with(id: &str) -> EmoticonPackage {
        EmoticonPackage {
            emoticons: vec![Emoticon {
                id: id.to_owned(),
                name: String::new(),
                image_url: String::new(),
                is_available: true,
            }],
            ..package(1)
        }
    }

    #[test]
    fn text_emoji_use_eight_columns() {
        assert_eq!(columns(&package_with("emoji_1")), 8);
    }

    #[test]
    fn official_stickers_use_four_columns() {
        assert_eq!(columns(&package_with("official_1")), 4);
    }

    #[test]
    fn other_stickers_use_six_columns() {
        assert_eq!(columns(&package_with("room_1_2")), 6);
    }

    #[test]
    fn official_cells_are_shorter_than_wide() {
        let packages = [package_with("official_1")];
        let shown = shown_package(&packages, 0);
        assert!(cell_height(&shown, 80.0) < 80.0);
    }

    #[test]
    fn first_non_empty_package_is_shown_without_recent_emoticons() {
        let packages = [package(1), package_with("emoji_1")];
        assert_eq!(
            current_tab(&packages, false, None),
            Some(EmoticonTab::Package(1))
        );
    }

    #[test]
    fn recent_tab_is_shown_when_nothing_is_selected() {
        let packages = [package_with("emoji_1")];
        assert_eq!(
            current_tab(&packages, true, None),
            Some(EmoticonTab::Recent)
        );
    }

    /// 两个表情包编号一样时, 只有点过的那个是选中的
    #[test]
    fn packages_with_the_same_id_are_told_apart() {
        let packages = [package_with("emoji_1"), package_with("emoji_2")];
        assert_eq!(
            current_tab(&packages, false, Some(EmoticonTab::Package(1))),
            Some(EmoticonTab::Package(1))
        );
    }

    /// 换了直播间, 选过的表情包不在了
    #[test]
    fn missing_selection_falls_back_to_the_first_package() {
        let packages = [package_with("emoji_1")];
        assert_eq!(
            current_tab(&packages, false, Some(EmoticonTab::Package(9))),
            Some(EmoticonTab::Package(0))
        );
    }

    #[test]
    fn sent_emoticon_moves_to_the_front_of_recent() {
        let mut recent = vec!["a".to_owned(), "b".to_owned()];
        remember_recent(&mut recent, "b");
        assert_eq!(recent, ["b", "a"]);
    }

    #[test]
    fn recent_keeps_a_limited_number_of_emoticons() {
        let mut recent = Vec::new();
        (0..RECENT_LIMIT + 3).for_each(|index| remember_recent(&mut recent, &index.to_string()));
        assert_eq!(recent.len(), RECENT_LIMIT);
    }

    #[test]
    fn recent_skips_emoticons_this_room_does_not_have() {
        let packages = [package_with("emoji_1")];
        let recent = ["room_9".to_owned(), "emoji_1".to_owned()];
        let ids: Vec<_> = recent_emoticons(&packages, &recent)
            .iter()
            .map(|emoticon| emoticon.id.as_str())
            .collect();
        assert_eq!(ids, ["emoji_1"]);
    }
}
