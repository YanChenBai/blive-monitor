//! 选表情的弹层: 上面是表情包的标签, 下面是选中的表情包, 点一下直接发送

use blm_api::{ApiError, Emoticon, EmoticonPackage, Message as Danmaku};
use blm_layout::PaneId;
use blm_ui::{disabled, popover, pressable, selected, theme};
use rune::{Align, El, ScrollSpec, Side, SurfaceFit, Tx, col, el, row, text};

use super::{MainWindow, Overlay, composer, pane};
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

/// 通用表情标识的开头
const OFFICIAL_PREFIX: &str = "official_";

/// 表情包标签的高度
const TAB_HEIGHT: f32 = 28.0;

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

/// 所有表情的图片地址
fn image_urls(packages: &[EmoticonPackage]) -> Vec<String> {
    packages
        .iter()
        .flat_map(|package| &package.emoticons)
        .map(|emoticon| emoticon.image_url.clone())
        .collect()
}

/// 表情弹层, 挂在输入框的表情按钮上面
///
/// 和窗格共用悬停状态, 鼠标移到弹层上时控件不消失
pub(super) fn view(window: &MainWindow, pane: PaneId, room_id: u64, is_from_popover: bool) -> El {
    let packages: Vec<&EmoticonPackage> = window
        .composer
        .emoticons
        .get(&room_id)
        .map(|packages| {
            packages
                .iter()
                .filter(|package| !package.emoticons.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let is_loaded = window.composer.emoticons.contains_key(&room_id);

    let content = match current_package(&packages, window.composer.emoticon_tab) {
        Some(current) => col()
            .gap(8.0)
            .child(tabs(&packages, current.id))
            .child(grid(window, pane, room_id, current)),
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

/// 表情包每行放几个: 文字表情 8 个, 通用表情 4 个, 其他 6 个
fn columns(package: &EmoticonPackage) -> u8 {
    let Some(first) = package.emoticons.first() else {
        return COLUMNS;
    };

    if first.is_text() {
        TEXT_COLUMNS
    } else if first.id.starts_with(OFFICIAL_PREFIX) {
        OFFICIAL_COLUMNS
    } else {
        COLUMNS
    }
}

/// 选中的表情包, 没选过或者选的不在了时用第一个
fn current_package<'a>(
    packages: &[&'a EmoticonPackage],
    selected: Option<u64>,
) -> Option<&'a EmoticonPackage> {
    let chosen = packages.iter().find(|package| Some(package.id) == selected);

    chosen.or(packages.first()).copied()
}

/// 表情包的标签, 一行放不下时横向滚动
fn tabs(packages: &[&EmoticonPackage], current: u64) -> El {
    let tabs = packages.iter().map(|package| {
        let id = package.id;
        let tab = pressable(row(), format!("emoticons/tab/{id}"), &package.name)
            .h(TAB_HEIGHT)
            .px(10.0)
            .items_center()
            .radius(TAB_HEIGHT / 2.0)
            .hover_fill(theme::HOVER_FILL)
            .on_press(move |window: &mut MainWindow| window.composer.emoticon_tab = Some(id))
            .child(
                text(package.name.as_str())
                    .font(theme::TEXT_SMALL)
                    .color(theme::FOREGROUND)
                    .nowrap(),
            );

        selected(tab, id == current)
    });

    row()
        .key("emoticons/tabs")
        .w(WIDTH)
        .gap(4.0)
        // 滚动区域会裁掉超出的部分, 留出选中标签阴影的位置
        .padding(TAB_SHADOW_ROOM)
        .scroll_x()
        .children(tabs)
}

/// 选中的表情包里的表情, 高度固定, 换标签时弹层不跳
fn grid(window: &MainWindow, pane: PaneId, room_id: u64, package: &EmoticonPackage) -> El {
    let columns = columns(package);
    let cell_size = WIDTH / f32::from(columns);

    let rows = package
        .emoticons
        .chunks(usize::from(columns))
        .map(|emoticons| {
            row().children(
                emoticons
                    .iter()
                    .map(|emoticon| cell(window, pane, room_id, emoticon, cell_size)),
            )
        });

    col()
        .key(format!("emoticons/package/{}", package.id))
        .w(WIDTH)
        .h(GRID_HEIGHT)
        .scroll(ScrollSpec::default())
        .children(rows)
}

/// 一个表情: 文字表情点了写进输入框, 图片表情点了直接发送; 当前账号不能用的变暗
fn cell(window: &MainWindow, pane: PaneId, room_id: u64, emoticon: &Emoticon, size: f32) -> El {
    let picture_size = size - CELL_PADDING * 2.0;
    let picture = el().size(picture_size, picture_size).a11y_hidden();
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
        .size(size, size)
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
    fn first_package_is_shown_when_nothing_is_selected() {
        let packages = [package(1), package(2)];
        let packages: Vec<_> = packages.iter().collect();
        assert_eq!(
            current_package(&packages, None).map(|package| package.id),
            Some(1)
        );
    }

    #[test]
    fn selected_package_is_shown() {
        let packages = [package(1), package(2)];
        let packages: Vec<_> = packages.iter().collect();
        assert_eq!(
            current_package(&packages, Some(2)).map(|package| package.id),
            Some(2)
        );
    }

    /// 换了直播间, 选过的表情包不在了
    #[test]
    fn missing_selection_falls_back_to_the_first_package() {
        let packages = [package(1)];
        let packages: Vec<_> = packages.iter().collect();
        assert_eq!(
            current_package(&packages, Some(9)).map(|package| package.id),
            Some(1)
        );
    }
}
