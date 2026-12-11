use std::borrow::Cow;

use blm_api::Room;
use blm_layout::PaneId;
use blm_search::{Target, parse_target};
use blm_ui::{
    avatar, list_item, live_indicator, modal_surface_from, modal_surface_width, selected,
    text_field, theme,
};
use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, row, spacer, text};

use super::MainWindow;

/// 搜索框的宽度
const WIDTH: f32 = 560.0;

/// 列表上下留给选中行阴影的空间
const SHADOW_ROOM: f32 = 4.0;

/// 结果列表的最大高度, 超过时滚动
const LIST_MAX_HEIGHT: f32 = 400.0;

/// 结果里头像的大小
const AVATAR: f32 = 32.0;

/// 输入框的高度
const INPUT_HEIGHT: f32 = 44.0;

/// 内容和模态框边缘的距离, 让列表项的圆角和模态框的同心
const PADDING: f32 = theme::RADIUS_MODAL - theme::RADIUS;

/// 选中的直播间放到哪里
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    /// 放进空窗格, 有指定的就优先用它
    Add(Option<PaneId>),

    /// 替换这个窗格里的内容
    Replace(PaneId),
}

/// 搜索框的状态
pub(super) struct Search {
    /// 输入的文字
    edit: TextEdit,

    /// 选中后放到哪里
    purpose: Purpose,

    /// 选中第几个结果
    selected: usize,

    /// `selected` 对应的查询文字, 文字改变后重新从第一项开始
    selected_for: String,
}

/// 搜索结果里的一项
#[derive(Clone, Debug, PartialEq)]
enum Entry<'a> {
    /// 添加过的直播间
    Known(&'a Room),

    /// 输入了号码或链接, 但没有添加过
    New(u64),
}

impl Default for Search {
    fn default() -> Self {
        Self::new(Purpose::Add(None))
    }
}

impl Search {
    /// 打开空的搜索框
    pub(super) fn new(purpose: Purpose) -> Self {
        Self {
            edit: TextEdit::default(),
            purpose,
            selected: 0,
            selected_for: String::new(),
        }
    }

    /// 当前选中第几个结果, 文字改变后回到第一个
    pub(super) fn selected(&self) -> usize {
        if self.selected_for == self.edit.text {
            self.selected
        } else {
            0
        }
    }

    /// 选中一个结果
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.selected_for.clone_from(&self.edit.text);
    }
}

impl Entry<'_> {
    /// 要播放的房间号, 可能是短号
    fn room_id(&self) -> u64 {
        match self {
            Self::Known(room) => room.id,
            Self::New(id) => *id,
        }
    }
}

/// 当前的搜索结果, 没有添加过的房间号排在最前
fn entries(window: &MainWindow) -> Vec<Entry<'_>> {
    let query = window.search.edit.text.as_str();
    let new = match parse_target(query) {
        Some(Target::Room(id)) if id > 0 && window.library.find(id).is_none() => {
            Some(Entry::New(id))
        }
        _ => None,
    };

    new.into_iter()
        .chain(window.library.search(query).map(Entry::Known))
        .collect()
}

/// 播放一个结果并关闭搜索框
fn submit(window: &mut MainWindow, index: usize, tx: &mut Tx) {
    let Some(room_id) = entries(window).get(index).map(Entry::room_id) else {
        return;
    };

    let purpose = window.search.purpose;
    window.close_overlay();
    window.play(room_id, purpose, tx);
}

/// 用上下方向键选择, 其他按键交给输入框
///
/// 要在输入框处理之前拦下, 否则方向键只会移动光标
fn handle_key(window: &mut MainWindow, event: &KeyEvent, tx: &mut Tx) -> bool {
    let list = entries(window);
    let selected = window.search.selected();
    let next = match event.key {
        Key::Down if selected + 1 < list.len() => selected + 1,
        Key::Up => selected.saturating_sub(1),
        _ => return false,
    };

    let target_key = list.get(next).map(entry_key);
    window.search.select(next);
    if let Some(key) = target_key {
        tx.scroll_into_view(key);
    }

    true
}

/// 生成搜索框
pub(super) fn view(window: &MainWindow) -> [El; 2] {
    let input = text_field(
        "search/input",
        "主播、标题、房间号或链接",
        &window.search.edit,
    )
    .w_full()
    .h(INPUT_HEIGHT)
    .radius(INPUT_HEIGHT / 2.0)
    .px(16.0)
    .autofocus()
    .on_edit(|window: &mut MainWindow| &mut window.search.edit)
    .on_input_key(handle_key)
    .on_submit(|window: &mut MainWindow, tx| {
        let selected = window.search.selected();
        submit(window, selected, tx);
    });

    let entries = entries(window);
    let list = if entries.is_empty() {
        empty_view(&window.search.edit.text)
    } else {
        let selected = window.search.selected();
        let rows = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| entry_view(window, index, entry, index == selected));

        col()
            .key("search/list")
            .w_full()
            .max_h(LIST_MAX_HEIGHT)
            // 滚动区域会裁掉超出的部分, 留出选中行阴影的位置
            .py(SHADOW_ROOM)
            .scroll(ScrollSpec::default())
            .gap(2.0)
            .children(rows)
    };

    // 窗口很窄时跟着变窄, 不超出窗口
    let content = col()
        .w(WIDTH.min(modal_surface_width(window.size.0)))
        .padding(PADDING)
        .gap(8.0)
        .child(input)
        .child(list)
        .child(hint_view(window.search.purpose));

    modal_surface_from(
        "search",
        "搜索",
        content,
        window.modal_origin,
        MainWindow::close_overlay,
    )
}

/// 没有结果时的提示
fn empty_view(query: &str) -> El {
    let message = if query.trim().is_empty() {
        "输入房间号或直播间链接"
    } else {
        "没有找到，可以输入房间号或直播间链接"
    };

    row()
        .w_full()
        .center()
        .py(32.0)
        .child(text(message).font(theme::TEXT).color(theme::MUTED))
}

/// 结果的稳定标识
fn entry_key(entry: &Entry<'_>) -> String {
    format!("search/room/{}", entry.room_id())
}

/// 一个结果: 头像, 名字, 标题和开播状态
fn entry_view(window: &MainWindow, index: usize, entry: &Entry<'_>, is_selected: bool) -> El {
    let (name, detail, is_live) = match entry {
        Entry::Known(room) => (
            Cow::Borrowed(room.name.as_str()),
            Cow::Borrowed(room.title.as_str()),
            room.is_live,
        ),
        Entry::New(id) => (
            Cow::Owned(format!("直播间 {id}")),
            Cow::Borrowed("打开新的直播间"),
            false,
        ),
    };
    let avatar = match entry {
        Entry::Known(room) => window.avatar(room, AVATAR),
        Entry::New(_) => avatar(&name, None, AVATAR),
    };
    let status = is_live.then(|| live_indicator(theme::LIVE).help("直播中"));
    let labels = col()
        .min_w(0.0)
        .shrink()
        .child(
            text(name.as_ref())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .truncate(),
        )
        .child(
            text(detail.as_ref())
                .font(theme::TEXT_SMALL)
                .color(theme::MUTED)
                .truncate(),
        );

    let element = list_item(entry_key(entry), name.as_ref())
        .role("option")
        .on_press(move |window: &mut MainWindow, tx: &mut Tx| submit(window, index, tx))
        .child(avatar)
        .child(labels)
        .child(spacer())
        .children(status);

    selected(element, is_selected)
}

/// 底部的说明: 会放到哪里, 以及可用的按键
fn hint_view(purpose: Purpose) -> El {
    let destination = match purpose {
        Purpose::Add(Some(_)) => "放到选中的空窗格",
        Purpose::Add(None) => "放到空窗格，没有时切分最大的一个",
        Purpose::Replace(_) => "替换这个窗格的内容",
    };
    let hint = |label: &str| text(label).font(theme::TEXT_SMALL).color(theme::MUTED);

    row()
        .w_full()
        .px(10.0)
        .pt(4.0)
        .gap(14.0)
        // 窗口窄时说明文字先省略, 按键提示保持完整
        .child(hint(destination).truncate().min_w(0.0).shrink())
        .child(spacer())
        .child(hint("↑↓ 选择").nowrap())
        .child(hint("Enter 播放").nowrap())
        .child(hint("Esc 关闭").nowrap())
}
