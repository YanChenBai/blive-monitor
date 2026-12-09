//! 选表情的弹层: 上面是表情包的标签, 下面是选中的表情包, 点一下直接发送

use blm_api::{ApiError, Emoticon, EmoticonPackage, Message as Danmaku};
use blm_layout::PaneId;
use blm_ui::{disabled, popover, pressable, selected, theme};
use rune::{Align, El, ScrollSpec, Side, SurfaceFit, col, el, row, text};

use super::{MainWindow, Overlay, composer, pane};
use crate::background::Message;

/// 每个表情格子的边长
const CELL: f32 = 44.0;

/// 表情图片的边长, 四周留出悬停底色
const PICTURE: f32 = 36.0;

/// 每行多少个表情
const PER_ROW: u8 = 7;

/// 表情区域的高度, 更多时滚动
const GRID_HEIGHT: f32 = CELL * 5.0;

/// 弹层内容的宽度
const WIDTH: f32 = CELL * PER_ROW as f32;

/// 表情包标签的高度
const TAB_HEIGHT: f32 = 28.0;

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
        tx: &mut rune::Tx,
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

    /// 发送表情并关闭弹层
    fn send_emoticon(&mut self, room_id: u64, id: String) {
        self.close_overlay();
        self.send_danmaku(room_id, Danmaku::Emoticon { id });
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
            .child(grid(window, room_id, current)),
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
        .scroll_x()
        .children(tabs)
}

/// 选中的表情包里的表情, 高度固定, 换标签时弹层不跳
fn grid(window: &MainWindow, room_id: u64, package: &EmoticonPackage) -> El {
    let rows = package
        .emoticons
        .chunks(usize::from(PER_ROW))
        .map(|emoticons| {
            row().children(
                emoticons
                    .iter()
                    .map(|emoticon| cell(window, room_id, emoticon)),
            )
        });

    col()
        .key(format!("emoticons/package/{}", package.id))
        .w(WIDTH)
        .h(GRID_HEIGHT)
        .scroll(ScrollSpec::default())
        .children(rows)
}

/// 一个表情, 点一下发送; 当前账号不能用的变暗
fn cell(window: &MainWindow, room_id: u64, emoticon: &Emoticon) -> El {
    let picture = el().size(PICTURE, PICTURE).a11y_hidden();
    let picture = match window
        .pictures
        .as_ref()
        .and_then(|pictures| pictures.get(&emoticon.image_url))
    {
        Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fit),
        None => picture.radius(theme::RADIUS).fill(theme::HOVER_FILL),
    };

    let id = emoticon.id.clone();
    let help = if emoticon.is_available {
        emoticon.name.clone()
    } else {
        format!("{} (暂时不能使用)", emoticon.name)
    };
    let cell = pressable(row(), format!("emoticons/{}", emoticon.id), &emoticon.name)
        .size(CELL, CELL)
        .center()
        .radius(theme::RADIUS)
        .hover_fill(theme::HOVER_FILL)
        .help(help)
        .on_press(move |window: &mut MainWindow| window.send_emoticon(room_id, id.clone()))
        .child(picture);

    disabled(cell, !emoticon.is_available)
}

/// 没有表情可选时的说明
fn hint(message: &str) -> El {
    row()
        .key("emoticons/hint")
        .w(WIDTH)
        .h(CELL * 2.0)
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
