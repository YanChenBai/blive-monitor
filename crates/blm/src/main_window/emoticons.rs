//! 选表情的弹层: 按表情包分组, 点一下直接发送

use blm_api::{ApiError, Emoticon, EmoticonPackage, Message as Danmaku};
use blm_layout::PaneId;
use blm_ui::{disabled, popover, pressable, theme};
use rune::{Align, El, ScrollSpec, Side, SurfaceFit, col, el, row, text};

use super::{MainWindow, Overlay, composer, pane};
use crate::background::Message;

/// 每个表情格子的边长
const CELL: f32 = 44.0;

/// 表情图片的边长, 四周留出悬停底色
const PICTURE: f32 = 36.0;

/// 每行多少个表情
const PER_ROW: u8 = 7;

/// 弹层内容最高多少, 更多时滚动
const MAX_HEIGHT: f32 = 300.0;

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
            urls.iter().for_each(|url| self.request_picture(url));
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
        urls.iter().for_each(|url| self.request_picture(url));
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

        let outbox = services.background.outbox();
        let client = services.client.clone();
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
    let content = match window.composer.emoticons.get(&room_id) {
        Some(packages) if packages.iter().any(|package| !package.emoticons.is_empty()) => {
            let groups = packages
                .iter()
                .filter(|package| !package.emoticons.is_empty())
                .map(|package| group(window, room_id, package));
            col()
                .key("emoticons/list")
                .gap(10.0)
                .max_h(MAX_HEIGHT)
                .scroll(ScrollSpec::default())
                .children(groups)
        }
        Some(_) => hint("这个直播间没有可用的表情"),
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

/// 一个表情包: 名字和表情格子
fn group(window: &MainWindow, room_id: u64, package: &EmoticonPackage) -> El {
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
        .gap(2.0)
        .child(
            text(package.name.as_str())
                .font(theme::TEXT_SMALL)
                .color(theme::MUTED)
                .px(4.0),
        )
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
        .w(CELL * f32::from(PER_ROW))
        .h(CELL * 2.0)
        .center()
        .child(text(message).font(theme::TEXT).color(theme::MUTED))
}
