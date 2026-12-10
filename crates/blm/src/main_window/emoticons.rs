//! 选表情的弹层: 上面是表情包的标签, 下面是选中表情包里的表情

use blm_api::{ApiError, Emoticon, EmoticonPackage, Message as Danmaku};
use blm_store::FileCache;
use blm_ui::{disabled, popover, pressable, selected, theme};
use rune::{Align, El, ScrollSpec, Side, SurfaceFit, Tx, col, el, row, text};

use super::composer;
use super::{MainWindow, Overlay, pane};
use crate::accounts::AccountId;
use crate::background::Message;
use crate::live::LiveId;
use crate::saved;

/// 存表情列表的目录, 在数据目录里
const CACHE_DIRECTORY: &str = "cache/emoticons";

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

/// 常用和全部两个小标题上下的空白
const HEADING_PADDING: f32 = 4.0;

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
    pub(super) fn open_emoticons(&mut self, live_id: LiveId, room_id: u64) {
        let is_from_popover = matches!(self.overlay, Some(Overlay::Composer { .. }));
        self.flyout.close();
        self.overlay = Some(Overlay::Emoticons {
            live_id,
            room_id,
            is_from_popover,
        });

        if self.composer.emoticons.contains_key(&room_id) {
            self.request_visible_images(room_id);
            return;
        }
        self.request_emoticons(room_id);
    }

    /// 换到另一个表情包, 这时才下载它的图片
    fn select_emoticon_package(&mut self, index: usize) {
        self.composer.emoticon_tab = Some(index);
        if let Some(Overlay::Emoticons { room_id, .. }) = self.overlay {
            self.request_visible_images(room_id);
        }
    }

    /// 下载表情包的封面和正在看的表情包里的图片, 其他表情包切过去时再下载
    fn request_visible_images(&mut self, room_id: u64) {
        let Some(packages) = self.composer.emoticons.get(&room_id) else {
            return;
        };

        let urls = visible_image_urls(packages, self.composer.emoticon_tab);
        urls.iter().for_each(|url| self.request_image(url));
    }

    /// 本地存着的表情列表, 还没有拿到最新的时先显示它
    pub(super) fn receive_cached_emoticons(
        &mut self,
        room_id: u64,
        packages: Vec<EmoticonPackage>,
    ) {
        if self.composer.emoticons.contains_key(&room_id) {
            return;
        }

        self.composer.emoticons.insert(room_id, packages);
        self.request_visible_images(room_id);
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
            // 已经显示着本地存的列表, 照常用它
            Err(error) if self.composer.emoticons.contains_key(&room_id) => {
                tracing::warn!("更新表情失败：{error}");
                return;
            }
            Err(error) => {
                if matches!(self.overlay, Some(Overlay::Emoticons { room_id: open, .. }) if open == room_id)
                {
                    self.close_overlay();
                }
                self.show_notice(format!("获取表情失败：{error}"), tx);
                return;
            }
        };

        self.composer.emoticons.insert(room_id, packages);
        self.request_visible_images(room_id);
    }

    /// 选了一个表情
    ///
    /// 文字表情写进输入框, 弹层不关, 可以接着选; 图片表情直接发送并关闭弹层
    fn pick_emoticon(&mut self, live_id: LiveId, room_id: u64, emoticon: &Emoticon, tx: &mut Tx) {
        if emoticon.is_text() {
            self.composer.insert(room_id, &emoticon.name);
            tx.focus(composer::input_key(live_id), false);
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

        // 能用的表情跟着账号变, 按直播间和发弹幕的账号分开存
        let account = self
            .chosen_sender(room_id)
            .or_else(|| self.accounts.default_account().map(|account| account.id));
        let name = cache_name(room_id, account);
        let files = emoticon_cache();

        let outbox = services.background.outbox();
        let task = services.background.spawn(async move {
            if let Some(packages) = read_cache(files.clone(), name.clone()).await {
                outbox.send(Message::CachedEmoticons(room_id, packages));
            }

            let result = client.emoticons(room_id).await;
            if let (Ok(packages), Some(files)) = (&result, files) {
                write_cache(files, name, packages).await;
            }
            outbox.send(Message::Emoticons(room_id, result));
        });
        self.composer.emoticon_requests.insert(room_id, task);
    }
}

/// 表情包封面, 以及正在看的表情包里表情的图片地址
fn visible_image_urls(packages: &[EmoticonPackage], selected: Option<usize>) -> Vec<String> {
    let covers = packages
        .iter()
        .map(|package| &package.cover_url)
        .filter(|url| !url.is_empty());
    let current = current_package(packages, selected).and_then(|index| packages.get(index));
    let emoticons = current
        .into_iter()
        .flat_map(|package| package.recently_used.iter().chain(&package.emoticons))
        .map(|emoticon| &emoticon.image_url);

    covers.chain(emoticons).cloned().collect()
}

/// 存表情列表的地方, 找不到数据目录时不存
fn emoticon_cache() -> Option<FileCache> {
    match saved::data_directory() {
        Ok(directory) => Some(FileCache::new(&directory.join(CACHE_DIRECTORY))),
        Err(error) => {
            tracing::warn!("表情列表不保存到磁盘：{error:#}");
            None
        }
    }
}

/// 表情列表在缓存里的名字, 用本机的账号编号, 不含 B 站的用户 ID
fn cache_name(room_id: u64, account: Option<AccountId>) -> String {
    match account {
        Some(account) => format!("{room_id}#{}", account.0),
        None => format!("{room_id}#guest"),
    }
}

/// 读出存着的表情列表, 没有或者读不出来时为空
async fn read_cache(files: Option<FileCache>, name: String) -> Option<Vec<EmoticonPackage>> {
    let files = files?;
    let bytes = match tokio::task::spawn_blocking(move || files.read(&name)).await {
        Ok(Ok(bytes)) => bytes?,
        Ok(Err(error)) => {
            tracing::warn!("读取表情缓存失败：{error}");
            return None;
        }
        Err(error) => {
            tracing::warn!("读取表情缓存的线程出错：{error}");
            return None;
        }
    };

    // 格式变了或者文件坏了就当作没有, 拿到新的会覆盖它
    match serde_json::from_slice(&bytes) {
        Ok(packages) => Some(packages),
        Err(error) => {
            tracing::warn!("解析表情缓存失败：{error}");
            None
        }
    }
}

/// 存下最新的表情列表, 失败只影响下次打开的速度
async fn write_cache(files: FileCache, name: String, packages: &[EmoticonPackage]) {
    let bytes = match serde_json::to_vec(packages) {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!("保存表情缓存失败：{error}");
            return;
        }
    };

    match tokio::task::spawn_blocking(move || files.write(&name, &bytes)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!("保存表情缓存失败：{error}"),
        Err(error) => tracing::warn!("保存表情缓存的线程出错：{error}"),
    }
}

/// 表情弹层, 挂在输入框的表情按钮上面
///
/// 和窗格共用悬停状态, 鼠标移到弹层上时控件不消失
pub(super) fn view(
    window: &MainWindow,
    live_id: LiveId,
    room_id: u64,
    is_from_popover: bool,
) -> El {
    let packages: &[EmoticonPackage] = window
        .composer
        .emoticons
        .get(&room_id)
        .map_or(&[], Vec::as_slice);
    let is_loaded = window.composer.emoticons.contains_key(&room_id);

    let current = current_package(packages, window.composer.emoticon_tab);
    let content =
        match current.and_then(|index| packages.get(index).map(|package| (index, package))) {
            Some((index, package)) => col()
                .gap(8.0)
                .child(tabs(window, packages, index))
                .child(grid(window, live_id, room_id, index, package)),
            None if is_loaded => hint("这个直播间没有可用的表情"),
            None => hint("正在加载表情…"),
        };

    // 窄窗格的表情按钮在输入弹层里, 打开表情时输入弹层已经关上, 改挂在发弹幕按钮上
    let anchor = if is_from_popover {
        composer::compose_button_key(live_id)
    } else {
        composer::emoticon_button_key(live_id)
    };

    popover(
        format!("emoticons/{live_id:?}"),
        anchor,
        Side::Top,
        Align::End,
        content,
        MainWindow::close_overlay,
    )
    .hover_group_shared(pane::hover_group(live_id))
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

/// 要显示的表情包的位置: 选过并且还在的那个, 否则是第一个不空的
///
/// 用位置而不是表情包编号: 编号不保证唯一, 重复时两个标签会同时显示选中
fn current_package(packages: &[EmoticonPackage], selected: Option<usize>) -> Option<usize> {
    let is_shown = |index: &usize| {
        packages
            .get(*index)
            .is_some_and(|package| !package.emoticons.is_empty())
    };
    if let Some(index) = selected.filter(is_shown) {
        return Some(index);
    }

    packages
        .iter()
        .position(|package| !package.emoticons.is_empty())
}

/// 表情包的标签, 一行放不下时横向滚动
fn tabs(window: &MainWindow, packages: &[EmoticonPackage], current: usize) -> El {
    let tabs = packages
        .iter()
        .enumerate()
        .filter(|(_, package)| !package.emoticons.is_empty())
        .map(|(index, package)| tab(window, index, package, index == current));

    row()
        .key("emoticons/tabs")
        .w(WIDTH)
        .gap(4.0)
        // 滚动区域会裁掉超出的部分, 留出选中标签阴影的位置
        .padding(TAB_SHADOW_ROOM)
        .scroll_x()
        // 普通鼠标只有竖直滚轮, 不按 Shift 也能横向滚动标签
        .scroll_x_wheel(true)
        .children(tabs)
}

/// 一个表情包的标签, 点了换到它; 有封面时显示封面, 名字在悬停提示里
fn tab(window: &MainWindow, index: usize, package: &EmoticonPackage, is_current: bool) -> El {
    let face = if package.cover_url.is_empty() {
        text(package.name.as_str())
            .font(theme::TEXT_SMALL)
            .color(theme::FOREGROUND)
            .nowrap()
    } else {
        picture(window, &package.cover_url, TAB_PICTURE, TAB_PICTURE)
    };

    let button = pressable(row(), format!("emoticons/tab/{index}"), &package.name)
        .h(TAB_HEIGHT)
        .min_w(TAB_HEIGHT)
        .px(8.0)
        .center()
        .radius(TAB_HEIGHT / 2.0)
        .hover_fill(theme::HOVER_FILL)
        .help(package.name.as_str())
        .on_press(move |window: &mut MainWindow| window.select_emoticon_package(index))
        .child(face);

    selected(button, is_current)
}

/// 表情包里的表情, 高度固定, 换标签时弹层不跳
///
/// B 站记了最近用过的表情时, 先放在常用下面, 再列出全部
fn grid(
    window: &MainWindow,
    live_id: LiveId,
    room_id: u64,
    index: usize,
    package: &EmoticonPackage,
) -> El {
    let columns = columns(package);
    let width = WIDTH / f32::from(columns);
    let height = cell_height(package, columns, width);
    let section = |name: &'static str, emoticons: &[Emoticon]| {
        emoticons
            .chunks(usize::from(columns))
            .map(move |emoticons| {
                let cells = emoticons
                    .iter()
                    .map(|emoticon| cell(window, live_id, room_id, name, emoticon, width, height));
                row().children(cells)
            })
            .collect::<Vec<_>>()
    };

    let content = col()
        .key(format!("emoticons/package/{index}"))
        .w(WIDTH)
        .h(GRID_HEIGHT)
        .scroll(ScrollSpec::default());
    if package.recently_used.is_empty() {
        return content.children(section("all", &package.emoticons));
    }

    content
        .child(heading("常用"))
        .children(section("recent", &package.recently_used))
        .child(heading("全部"))
        .children(section("all", &package.emoticons))
}

/// 表情区域里分段的小标题
fn heading(name: &str) -> El {
    text(name)
        .font(theme::TEXT_SMALL)
        .color(theme::MUTED)
        .px(CELL_PADDING)
        .py(HEADING_PADDING)
}

/// 格子的高度: 通用表情是横向的, 格子矮一些; 其他是正方形
fn cell_height(package: &EmoticonPackage, columns: u8, width: f32) -> f32 {
    let is_official = package.emoticons.first().is_some_and(is_official);
    if is_official && columns == OFFICIAL_COLUMNS {
        width * OFFICIAL_CELL_RATIO
    } else {
        width
    }
}

/// 一个表情: 文字表情点了写进输入框, 图片表情点了直接发送; 当前账号不能用的变暗
///
/// 同一个表情会同时出现在常用和全部里, `section` 用来区分它们的标识
fn cell(
    window: &MainWindow,
    live_id: LiveId,
    room_id: u64,
    section: &str,
    emoticon: &Emoticon,
    width: f32,
    height: f32,
) -> El {
    let image = picture(
        window,
        &emoticon.image_url,
        width - CELL_PADDING * 2.0,
        height - CELL_PADDING * 2.0,
    );

    let picked = emoticon.clone();
    let help = if emoticon.is_available {
        emoticon.name.clone()
    } else {
        format!("{} (暂时不能使用)", emoticon.name)
    };
    let key = format!("emoticons/{section}/{}", emoticon.id);
    let cell = pressable(row(), key, &emoticon.name)
        .size(width, height)
        .center()
        .radius(theme::RADIUS)
        .hover_fill(theme::HOVER_FILL)
        .help(help)
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| {
            window.pick_emoticon(live_id, room_id, &picked, tx);
        })
        .child(image);

    disabled(cell, !emoticon.is_available)
}

/// 下载好的图片, 还没下载好时是灰色的占位
fn picture(window: &MainWindow, url: &str, width: f32, height: f32) -> El {
    let picture = el().size(width, height).a11y_hidden();

    match window
        .pictures
        .as_ref()
        .and_then(|pictures| pictures.get(url))
    {
        Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fit),
        None => picture.radius(theme::RADIUS).fill(theme::HOVER_FILL),
    }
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
            recently_used: Vec::new(),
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

    /// 两个表情包, 每个有一张图片, 地址是 `a` 和 `b`
    fn two_packages() -> Vec<EmoticonPackage> {
        ["a", "b"]
            .into_iter()
            .map(|url| {
                let mut package = package_with("official_1");
                package.emoticons[0].image_url = url.to_owned();
                package
            })
            .collect()
    }

    #[test]
    fn only_the_shown_package_images_are_requested() {
        let urls = visible_image_urls(&two_packages(), Some(1));
        assert_eq!(urls, ["b"]);
    }

    #[test]
    fn first_package_images_are_requested_before_choosing() {
        let urls = visible_image_urls(&two_packages(), None);
        assert_eq!(urls, ["a"]);
    }

    #[test]
    fn cache_is_kept_per_account() {
        let first = cache_name(1, Some(AccountId(1)));
        assert_ne!(first, cache_name(1, Some(AccountId(2))));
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
        let package = package_with("official_1");
        assert!(cell_height(&package, OFFICIAL_COLUMNS, 80.0) < 80.0);
    }

    #[test]
    fn first_non_empty_package_is_shown_when_nothing_is_selected() {
        let packages = [package(1), package_with("emoji_1")];
        assert_eq!(current_package(&packages, None), Some(1));
    }

    /// 两个表情包编号一样时, 只有点过的那个是选中的
    #[test]
    fn packages_with_the_same_id_are_told_apart() {
        let packages = [package_with("emoji_1"), package_with("emoji_2")];
        assert_eq!(current_package(&packages, Some(1)), Some(1));
    }

    /// 换了直播间, 选过的表情包不在了
    #[test]
    fn missing_selection_falls_back_to_the_first_package() {
        let packages = [package_with("emoji_1")];
        assert_eq!(current_package(&packages, Some(9)), Some(0));
    }
}
