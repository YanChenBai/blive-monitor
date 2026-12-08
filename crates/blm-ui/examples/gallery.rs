//! 展示全部组件和各种状态。
//!
//! 打开窗口：`cargo run -p blm-ui --example gallery`。
//! 截图：加上 `-- --snap 图片.png --settle --scene menu`，场景有 `menu` 和 `modal`。

use blm_ui::{
    ButtonKind, Slider, avatar, button, disabled, icon_button, icons, menu_directions, menu_item,
    menu_panel, menu_separator, modal, popover, selected, text_field, theme,
};
use rune::{Align, AppSpec, Cx, El, Side, TextEdit, col, row, text};

const WINDOW_SIZE: (f32, f32) = (760.0, 520.0);

#[derive(Default)]
struct Gallery {
    level: f32,
    edit: TextEdit,
    open: Open,
}

#[derive(Default, PartialEq)]
enum Open {
    #[default]
    Nothing,
    Menu,
    Modal,
}

fn main() {
    rune::run(AppSpec::<Gallery> {
        scenes: &[
            ("menu", |gallery| gallery.open = Open::Menu),
            ("modal", |gallery| gallery.open = Open::Modal),
        ],
        ..AppSpec::new("组件", WINDOW_SIZE, Gallery::new, view)
    });
}

impl Gallery {
    fn new() -> Self {
        Self {
            level: 40.0,
            ..Self::default()
        }
    }

    fn close(&mut self) {
        self.open = Open::Nothing;
    }
}

fn view(gallery: &Gallery, _: &mut Cx<Gallery>) -> El {
    let page = col()
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(20.0)
        .items_start()
        .fill(theme::BACKGROUND)
        .child(buttons())
        .child(icon_buttons())
        .child(sliders(gallery.level))
        .child(fields(gallery));

    match gallery.open {
        Open::Nothing => page,
        Open::Menu => page.child(menu()),
        Open::Modal => page.child(dialog()),
    }
}

fn buttons() -> El {
    let kinds = [
        ("primary", "主要操作", ButtonKind::Primary),
        ("secondary", "普通操作", ButtonKind::Secondary),
        ("danger", "退出账号", ButtonKind::Danger),
    ];

    row()
        .gap(8.0)
        .children(kinds.map(|(key, label, kind)| button(key, label, kind)))
        .child(disabled(
            button("off", "不可用", ButtonKind::Secondary),
            true,
        ))
        .child(
            button("open-modal", "打开模态框", ButtonKind::Secondary)
                .on_press(|gallery: &mut Gallery| gallery.open = Open::Modal),
        )
        .child(
            button("open-menu", "打开菜单", ButtonKind::Secondary)
                .on_press(|gallery: &mut Gallery| gallery.open = Open::Menu),
        )
}

fn icon_buttons() -> El {
    let glyphs = [
        &icons::PANES,
        &icons::SEARCH,
        &icons::MIXER,
        &icons::LAYOUT,
        &icons::PIN,
        &icons::MINIMIZE,
        &icons::MAXIMIZE,
        &icons::CLOSE,
        &icons::PAUSE,
        &icons::PLAY,
        &icons::REFRESH,
        &icons::VOLUME,
        &icons::VOLUME_OFF,
        &icons::DANMAKU,
        &icons::EMOTICON,
        &icons::EXPAND,
        &icons::EXTERNAL,
        &icons::PLUS,
        &icons::CHECK,
        &icons::CHEVRON_RIGHT,
    ];

    row()
        .gap(4.0)
        .center_y()
        .children(glyphs.map(|glyph| icon_button(glyph.name, glyph, glyph.name)))
        .child(selected(
            icon_button("selected", &icons::DANMAKU, "选中"),
            true,
        ))
        .child(disabled(
            icon_button("disabled", &icons::DANMAKU, "不可用"),
            true,
        ))
}

fn sliders(level: f32) -> El {
    let set = |gallery: &mut Gallery, value| gallery.level = value;

    row()
        .gap(24.0)
        .center_y()
        .child(Slider::new("horizontal", "横向", level).build(set))
        .child(
            Slider::new("vertical", "竖向", level)
                .vertical()
                .length(120.0)
                .build(set),
        )
        .child(
            text(format!("{level:.0}"))
                .font(theme::TEXT)
                .color(theme::MUTED),
        )
}

fn fields(gallery: &Gallery) -> El {
    row()
        .gap(12.0)
        .center_y()
        .child(avatar("猫咖日常", None, 24.0))
        .child(avatar("深夜电台", None, 32.0))
        .child(
            text_field("field", "最多 20 个字", &gallery.edit)
                .w(240.0)
                .max_len(20)
                .on_edit(|gallery: &mut Gallery| &mut gallery.edit),
        )
}

fn menu() -> El {
    let items = [
        menu_item("menu/expand", &icons::EXPAND, "独占整个窗口").on_press(Gallery::close),
        menu_item("menu/external", &icons::EXTERNAL, "独立窗口").on_press(Gallery::close),
        menu_separator(),
        menu_directions(
            "menu/add",
            "添加窗格",
            |side| side != Side::Top,
            |gallery: &mut Gallery, _| gallery.close(),
        ),
        menu_separator(),
        disabled(
            menu_item("menu/close", &icons::CLOSE, "移出窗格").on_press(Gallery::close),
            true,
        ),
    ];

    popover(
        "menu",
        "open-menu",
        Side::Bottom,
        Align::Start,
        menu_panel("窗格", items),
        Gallery::close,
    )
}

fn dialog() -> El {
    let message = text("退出后会删除保存在本机的登录信息。")
        .font(theme::TEXT)
        .color(theme::MUTED);
    let actions = row()
        .gap(8.0)
        .justify_end()
        .child(button("cancel", "取消", ButtonKind::Secondary).on_press(Gallery::close))
        .child(button("confirm", "退出账号", ButtonKind::Danger).on_press(Gallery::close));

    modal(
        "dialog",
        "退出账号",
        col().w(360.0).gap(16.0).child(message).child(actions),
        Gallery::close,
    )
}
