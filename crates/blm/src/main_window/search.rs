//! 搜索框：从添加过的直播间里找，或者输入房间号和链接。

use blm_api::Room;
use blm_layout::PaneId;
use blm_search::{Target, parse_target};
use blm_ui::{avatar, modal_surface, selected, text_field, theme};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, spacer, text};

use super::MainWindow;

const WIDTH: f32 = 560.0;
const LIST_MAX_HEIGHT: f32 = 400.0;
const AVATAR: f32 = 32.0;

/// 选中的直播间放到哪里。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    /// 放进空窗格，有指定的就优先用它。
    Add(Option<PaneId>),

    /// 替换这个窗格里的内容。
    Replace(PaneId),
}

pub(super) struct Search {
    edit: TextEdit,
    purpose: Purpose,
    selected: usize,

    /// `selected` 对应的查询文字，文字改变后重新从第一项开始。
    selected_for: String,
}

/// 搜索结果里的一项。
#[derive(Clone, Debug, PartialEq)]
enum Entry<'a> {
    Known(&'a Room),

    /// 输入了号码或链接，但没有添加过。
    New(u64),
}

impl Default for Search {
    fn default() -> Self {
        Self::new(Purpose::Add(None))
    }
}

impl Search {
    pub(super) fn new(purpose: Purpose) -> Self {
        Self {
            edit: TextEdit::default(),
            purpose,
            selected: 0,
            selected_for: String::new(),
        }
    }

    fn selected(&self) -> usize {
        if self.selected_for == self.edit.text {
            self.selected
        } else {
            0
        }
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.selected_for.clone_from(&self.edit.text);
    }
}

impl Entry<'_> {
    fn room_id(&self) -> u64 {
        match self {
            Self::Known(room) => room.id,
            Self::New(id) => *id,
        }
    }
}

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

fn submit(window: &mut MainWindow, index: usize, tx: &mut Tx) {
    let Some(room_id) = entries(window).get(index).map(Entry::room_id) else {
        return;
    };

    let purpose = window.search.purpose;
    window.close_overlay();
    window.play(room_id, purpose, tx);
}

fn handle_key(window: &mut MainWindow, event: &KeyEvent, tx: &mut Tx) -> bool {
    let count = entries(window).len();
    let selected = window.search.selected();
    let next = match event.key {
        Key::Down if selected + 1 < count => selected + 1,
        Key::Up => selected.saturating_sub(1),
        _ => return false,
    };

    window.search.select(next);
    if let Some(entry) = entries(window).get(next) {
        tx.scroll_into_view(entry_key(entry));
    }

    true
}

pub(super) fn view(window: &MainWindow) -> El {
    let input = text_field(
        "search/input",
        "主播、标题、房间号或链接",
        &window.search.edit,
    )
    .h(48.0)
    .px(16.0)
    .border(0.0, theme::BORDER)
    .autofocus()
    .on_edit(|window: &mut MainWindow| &mut window.search.edit)
    .on_key(handle_key)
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
            .scroll(ScrollSpec::default())
            .padding(8.0)
            .children(rows)
    };

    let content = col()
        .w(WIDTH)
        .child(input)
        .child(el().w_full().h(1.0).fill(theme::BORDER))
        .child(list)
        .child(el().w_full().h(1.0).fill(theme::BORDER))
        .child(hint_view(window.search.purpose));

    modal_surface("search", "搜索", content, MainWindow::close_overlay)
}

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

fn entry_key(entry: &Entry<'_>) -> String {
    format!("search/room/{}", entry.room_id())
}

fn entry_view(window: &MainWindow, index: usize, entry: &Entry<'_>, is_selected: bool) -> El {
    let (name, detail, is_live) = match entry {
        Entry::Known(room) => (room.name.clone(), room.title.clone(), room.is_live),
        Entry::New(id) => (format!("直播间 {id}"), "打开新的直播间".to_owned(), false),
    };
    let avatar = match entry {
        Entry::Known(room) => window.avatar(room, AVATAR),
        Entry::New(_) => avatar(&name, None, AVATAR),
    };
    let status = is_live.then(|| {
        text("直播中")
            .font(theme::TEXT_SMALL)
            .color(theme::LIVE)
            .nowrap()
    });
    let labels = col()
        .min_w(0.0)
        .shrink()
        .child(
            text(name.as_str())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .truncate(),
        )
        .child(
            text(detail)
                .font(theme::TEXT_SMALL)
                .color(theme::MUTED)
                .truncate(),
        );

    let element = row()
        .key(entry_key(entry))
        .role("option")
        .label(name.as_str())
        .w_full()
        .center_y()
        .gap(10.0)
        .px(8.0)
        .py(6.0)
        .radius(theme::RADIUS)
        .cursor(Cursor::Pointer)
        .hover_fill(theme::CARD)
        .on_press_tx(move |window: &mut MainWindow, tx| submit(window, index, tx))
        .child(avatar)
        .child(labels)
        .child(spacer())
        .children(status);

    selected(element, is_selected)
}

fn hint_view(purpose: Purpose) -> El {
    let destination = match purpose {
        Purpose::Add(Some(_)) => "放到选中的空窗格",
        Purpose::Add(None) => "放到空窗格，没有时切分最大的一个",
        Purpose::Replace(_) => "替换这个窗格的内容",
    };
    let hint = |label: &str| text(label).font(theme::TEXT_SMALL).color(theme::MUTED);

    row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(14.0)
        .child(hint(destination))
        .child(spacer())
        .child(hint("↑↓ 选择"))
        .child(hint("Enter 播放"))
        .child(hint("Esc 关闭"))
}
