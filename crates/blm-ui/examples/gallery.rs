//! 展示全部组件和各种状态, 用来验收外观和交互
//!
//! - 打开窗口: `cargo run -p blm-ui --example gallery`
//! - 截图: 加上 `-- --snap 图片.png --settle --scene menu`, 场景有 `menu`, `modal` 和 `flyout`
//!
//! 背景是几团彩色的光, 代替直播画面, 这样才看得出玻璃的模糊和透光

use blm_ui::{
    ButtonKind, Origin, Slider, avatar, badge, block_button, button, capsule, capsule_button,
    capsule_column, capsule_text, disabled, icon_button, icons, list_item, live_indicator,
    menu_directions, menu_item, menu_panel, menu_separator, modal_from, popover, selected,
    setting_slider, text_field, theme,
};
use rune::{Align, AppSpec, Color, Cx, El, Icon, Side, TextEdit, Tx, col, el, row, spacer, text};

/// 窗口的初始大小
const WINDOW_SIZE: (f32, f32) = (1180.0, 760.0);

/// 假画面的大小
const SCREEN_SIZE: (f32, f32) = (560.0, 315.0);

/// 演示用的清晰度
const QUALITIES: [&str; 4] = ["自动", "原画", "蓝光", "超清"];

/// 演示账号的名字
const ACCOUNTS: [&str; 3] = ["洛芷尘", "深夜电台", "猫咖日常"];

/// 展示用的状态
struct Gallery {
    /// 滑条共用的数值
    level: f32,

    /// 弹幕行数
    rows: f32,

    /// 弹幕字号
    font_size: f32,

    /// 是否在播放
    is_playing: bool,

    /// 默认账号的序号
    default_account: usize,

    /// 选中的清晰度的序号
    quality: usize,

    /// 输入框的内容
    edit: TextEdit,

    /// 当前打开的弹层
    open: Open,

    /// 模态框从哪里弹出
    origin: Origin,

    /// 窗口的大小, 用来算模态框弹出的位置
    size: (f32, f32),
}

/// 一次只能打开一个的弹层
#[derive(Clone, Copy, Default, PartialEq)]
enum Open {
    /// 没有打开
    #[default]
    Nothing,

    /// 菜单
    Menu,

    /// 账号模态框
    Modal,

    /// 弹幕设置
    Flyout,

    /// 清晰度
    Quality,
}

/// 打开展示窗口, 也可以用 `--snap` 截图
fn main() {
    rune::run(AppSpec::<Gallery> {
        scenes: &[
            ("menu", |gallery| gallery.open = Open::Menu),
            ("modal", |gallery| gallery.open = Open::Modal),
            ("flyout", |gallery| gallery.open = Open::Flyout),
            ("quality", |gallery| gallery.open = Open::Quality),
        ],
        ..AppSpec::new("组件", WINDOW_SIZE, Gallery::new, view)
    });
}

impl Gallery {
    /// 数值停在中间附近, 方便看清两侧
    fn new() -> Self {
        Self {
            level: 40.0,
            rows: 10.0,
            font_size: 24.0,
            is_playing: true,
            default_account: 0,
            quality: 1,
            edit: TextEdit::default(),
            open: Open::Nothing,
            origin: Origin::CENTER,
            size: WINDOW_SIZE,
        }
    }

    /// 关闭弹层
    fn close(&mut self) {
        self.open = Open::Nothing;
    }

    /// 从按下的位置打开模态框
    fn open_modal(&mut self, tx: &mut Tx) {
        self.origin = tx.press_point().map_or(Origin::CENTER, |point| {
            Origin::at([point.window_x, point.window_y], self.size)
        });
        self.open = Open::Modal;
    }
}

/// 左边是画面上的控件, 右边是其他组件, 最上层是打开的弹层
fn view(gallery: &Gallery, cx: &mut Cx<Gallery>) -> El {
    cx.help_look(theme::help_look());

    let left = col()
        .gap(24.0)
        .items_start()
        .child(section("画面上的胶囊控件", screen(gallery)))
        .child(section("按钮", buttons()))
        .child(section("图标", glyphs()));
    let right = col()
        .gap(24.0)
        .w(420.0)
        .child(section("滑条", sliders(gallery)))
        .child(section("列表", accounts(gallery, false)))
        .child(section("搜索结果", rooms()))
        .child(section("输入框和头像", fields(gallery)));

    let page = row()
        .w_full()
        .h_full()
        .padding(28.0)
        .gap(32.0)
        .items_start()
        .child(left)
        .child(right);

    let overlay = match gallery.open {
        Open::Nothing => Vec::new(),
        Open::Menu => vec![menu()],
        Open::Modal => account_modal(gallery).into(),
        Open::Flyout => vec![danmaku_flyout(gallery)],
        Open::Quality => vec![quality(gallery)],
    };

    backdrop()
        .on_layout(|gallery: &mut Gallery, [_, _, width, height]| {
            gallery.size = (width, height);
        })
        .child(page)
        .children(overlay)
}

/// 深色背景上的几团彩色光, 代替直播画面
fn backdrop() -> El {
    let glow = |x: f32, y: f32, radius: f32, color: Color| {
        el().absolute(x - radius, y - radius)
            .size(radius * 2.0, radius * 2.0)
            .radial_gradient(
                [0.5, 0.5],
                radius,
                [(0.0, color.alpha(0.55)), (1.0, color.alpha(0.0))],
            )
    };

    el().w_full()
        .h_full()
        .fill(theme::rgb(0x0b0b10))
        .child(glow(220.0, 180.0, 320.0, theme::ACCENT))
        .child(glow(900.0, 120.0, 300.0, theme::rgb(0x4f7cff)))
        .child(glow(760.0, 620.0, 360.0, theme::rgb(0xffb347)))
        .child(glow(120.0, 700.0, 260.0, theme::rgb(0x2dd4bf)))
}

/// 带标题的一组
fn section(title: &str, content: El) -> El {
    col()
        .gap(10.0)
        .child(text(title).font(theme::TEXT_SMALL).color(theme::MUTED))
        .child(content)
}

/// 一块假画面, 左下角, 右下角和右上角各有一条胶囊
fn screen(gallery: &Gallery) -> El {
    let (play_glyph, play_label) = if gallery.is_playing {
        (&icons::PAUSE, "暂停")
    } else {
        (&icons::PLAY, "播放")
    };
    let left = capsule(
        "screen/left",
        [
            icon_button("screen/play", play_glyph, play_label)
                .on_press(|gallery: &mut Gallery| gallery.is_playing = !gallery.is_playing),
            icon_button("screen/refresh", &icons::REFRESH, "刷新"),
            capsule_text("4:37:45"),
        ],
    );
    let right = capsule(
        "screen/right",
        [
            icon_button("screen/volume", &icons::VOLUME, "音量"),
            icon_button("screen/danmaku", &icons::DANMAKU, "弹幕设置")
                .on_press(|gallery: &mut Gallery| gallery.open = Open::Flyout),
            capsule_button("screen/quality", QUALITIES[gallery.quality])
                .on_press(|gallery: &mut Gallery| gallery.open = Open::Quality),
        ],
    );
    let caption = capsule(
        "screen/caption",
        [
            icon_button("screen/layout", &icons::LAYOUT, "布局"),
            icon_button("screen/pin", &icons::PIN, "置顶"),
            icon_button("screen/minimize", &icons::MINIMIZE, "最小化"),
            icon_button("screen/maximize", &icons::MAXIMIZE, "最大化"),
            icon_button("screen/close", &icons::CLOSE, "关闭"),
        ],
    );
    let rail = capsule_column(
        "screen/rail",
        [
            icon_button("screen/search", &icons::SEARCH, "搜索"),
            icon_button("screen/mixer", &icons::MIXER, "调音台"),
            avatar(ACCOUNTS[gallery.default_account], None, 28.0),
        ],
    );

    el().size(SCREEN_SIZE.0, SCREEN_SIZE.1)
        .radius(theme::RADIUS_POPOVER)
        .clip_rounded(theme::RADIUS_POPOVER)
        .fill(theme::rgb(0x20202a))
        .radial_gradient(
            [0.3, 0.35],
            [420.0, 260.0],
            [
                (0.0, theme::rgb(0xf6c1d4)),
                (0.45, theme::rgb(0x8a6fd1)),
                (1.0, theme::rgb(0x1a1a28)),
            ],
        )
        .child(rail.absolute(12.0, 70.0))
        .child(caption.absolute(SCREEN_SIZE.0 - 196.0, 12.0))
        .child(left.absolute(12.0, SCREEN_SIZE.1 - 50.0))
        .child(right.absolute(SCREEN_SIZE.0 - 160.0, SCREEN_SIZE.1 - 50.0))
}

/// 各种文字按钮
fn buttons() -> El {
    let kinds = [
        ("primary", "主要操作", ButtonKind::Primary),
        ("secondary", "普通操作", ButtonKind::Secondary),
        ("danger", "退出账号", ButtonKind::Danger),
    ];

    row()
        .gap(10.0)
        .children(kinds.map(|(key, label, kind)| button(key, label, kind)))
        .child(disabled(
            button("off", "不可用", ButtonKind::Secondary),
            true,
        ))
        .child(
            button("open-modal", "打开账号", ButtonKind::Secondary)
                .on_press_tx(Gallery::open_modal),
        )
        .child(
            button("open-menu", "打开菜单", ButtonKind::Secondary)
                .on_press(|gallery: &mut Gallery| gallery.open = Open::Menu),
        )
}

/// 所有图标
fn glyphs() -> El {
    let all: [&'static Icon; 28] = [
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
        &icons::COMPOSE,
        &icons::SEND,
        &icons::EMOTICON,
        &icons::EXPAND,
        &icons::EXTERNAL,
        &icons::PLUS,
        &icons::CHECK,
        &icons::CHEVRON_RIGHT,
        &icons::ARROW_LEFT,
        &icons::ARROW_UP,
        &icons::ARROW_DOWN,
        &icons::ARROW_RIGHT,
        &icons::USER,
        &icons::LOG_OUT,
    ];
    let [first, second] = [&all[..14], &all[14..]];
    let line = |glyphs: &[&'static Icon]| {
        capsule(
            format!("glyphs/{}", glyphs[0].name),
            glyphs
                .iter()
                .map(|glyph| icon_button(glyph.name, glyph, glyph.name)),
        )
    };

    col()
        .gap(8.0)
        .items_start()
        .child(line(first))
        .child(line(second))
}

/// 横向和竖向的滑条
fn sliders(gallery: &Gallery) -> El {
    let set = |gallery: &mut Gallery, value| gallery.level = value;

    row()
        .gap(24.0)
        .center_y()
        .child(
            Slider::new("horizontal", "横向", gallery.level)
                .length(220.0)
                .build(set),
        )
        .child(
            Slider::new("vertical", "竖向", gallery.level)
                .vertical()
                .length(110.0)
                .build(set),
        )
        .child(
            text(format!("{:.0}", gallery.level))
                .font(theme::TEXT)
                .color(theme::MUTED),
        )
}

/// 账号列表, 点击设为默认
///
/// 默认账号的头像有一圈强调色, 名字后面有标签; 退出按钮在行内, 不另占一列
///
/// `is_in_modal` 时外面已经有玻璃, 不再套一层卡片
fn accounts(gallery: &Gallery, is_in_modal: bool) -> El {
    let items = ACCOUNTS.iter().enumerate().map(|(index, name)| {
        let is_default = index == gallery.default_account;
        let picture = el()
            .padding(2.0)
            .radius(20.0)
            .border(
                1.5,
                if is_default {
                    theme::ACCENT
                } else {
                    Color::TRANSPARENT
                },
            )
            .child(avatar(name, None, 32.0));
        let badge = is_default.then(|| badge("默认", theme::ACCENT));
        let log_out = icon_button(format!("account/{index}/log-out"), &icons::LOG_OUT, "退出");
        let item = list_item(format!("account/{index}"), name)
            .on_press(move |gallery: &mut Gallery| gallery.default_account = index)
            .pr(4.0)
            .child(picture)
            .child(
                text(*name)
                    .font(theme::TEXT_STRONG)
                    .color(theme::FOREGROUND),
            )
            .children(badge)
            .child(spacer())
            .child(log_out);

        selected(item, is_default)
    });
    let list = col().w_full().gap(2.0).children(items);

    if is_in_modal {
        return list;
    }

    blm_ui::glass(
        list.w(360.0)
            .padding(theme::POPOVER_PADDING)
            .radius(theme::RADIUS_POPOVER),
        blm_ui::Glass::Regular,
    )
}

/// 搜索结果, 正在直播的用跳动的柱子标出
fn rooms() -> El {
    let rooms = [
        ("Asaki大人", "传奇耐揍王！", true),
        ("哔哩哔哩英雄联盟赛事", "【直播】OIG vs WEG", true),
        ("伊索尔Sol", "【歌杂】美丽国风龙～", false),
    ];
    let items = rooms
        .into_iter()
        .enumerate()
        .map(|(index, (name, title, is_live))| {
            let names = col()
                .min_w(0.0)
                .shrink()
                .child(text(name).font(theme::TEXT_STRONG).color(theme::FOREGROUND))
                .child(
                    text(title)
                        .font(theme::TEXT_SMALL)
                        .color(theme::MUTED)
                        .truncate(),
                );
            let item = list_item(format!("room/{index}"), name)
                .child(avatar(name, None, 32.0))
                .child(names)
                .child(spacer())
                .children(is_live.then(|| live_indicator(theme::LIVE)));

            selected(item, index == 0)
        });
    let list = col().w(360.0).gap(2.0).children(items);

    blm_ui::glass(
        list.padding(theme::POPOVER_PADDING)
            .radius(theme::RADIUS_POPOVER),
        blm_ui::Glass::Regular,
    )
}

/// 头像和输入框
fn fields(gallery: &Gallery) -> El {
    row()
        .gap(12.0)
        .center_y()
        .child(avatar("猫咖日常", None, 28.0))
        .child(avatar("深夜电台", None, 36.0))
        .child(
            text_field("field", "搜索直播间, 房间号或拼音", &gallery.edit)
                .w(280.0)
                .max_len(20)
                .on_edit(|gallery: &mut Gallery| &mut gallery.edit),
        )
}

/// 菜单, 包含不可用的项和方向按钮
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

/// 账号模态框, 从按下的位置弹出
fn account_modal(gallery: &Gallery) -> [El; 2] {
    let log_in =
        block_button("modal/log-in", "登录新账号", ButtonKind::Primary).on_press(Gallery::close);
    let content = col()
        .w(340.0)
        .gap(8.0)
        .child(accounts(gallery, true))
        .child(log_in);

    modal_from("modal", "账号", content, gallery.origin, Gallery::close)
}

/// 清晰度列表, 选中的一项是凸起的玻璃
fn quality(gallery: &Gallery) -> El {
    let items = QUALITIES.iter().enumerate().map(|(index, name)| {
        let item = list_item(format!("quality/{index}"), name)
            .justify_center()
            .on_press(move |gallery: &mut Gallery| {
                gallery.quality = index;
                gallery.close();
            })
            .child(text(*name).font(theme::TEXT).color(theme::FOREGROUND));

        selected(item, index == gallery.quality)
    });

    popover(
        "quality",
        "screen/quality",
        Side::Top,
        Align::Center,
        menu_panel("清晰度", items).min_w(112.0),
        Gallery::close,
    )
}

/// 弹幕设置, 从弹幕按钮上方长出来
fn danmaku_flyout(gallery: &Gallery) -> El {
    let rows = Slider::new("flyout/rows", "弹幕行数", gallery.rows)
        .range(1.0..=20.0)
        .length(150.0)
        .build(|gallery: &mut Gallery, value| gallery.rows = value);
    let font_size = Slider::new("flyout/font-size", "弹幕字号", gallery.font_size)
        .range(12.0..=48.0)
        .length(150.0)
        .build(|gallery: &mut Gallery, value| gallery.font_size = value);
    let apply = block_button("flyout/apply", "用于全部窗格", ButtonKind::Secondary)
        .on_press(Gallery::close)
        .mt(4.0);
    let content = col()
        .child(setting_slider("行数", format!("{:.0}", gallery.rows), rows).px(10.0))
        .child(setting_slider("字号", format!("{:.0}", gallery.font_size), font_size).px(10.0))
        .child(apply);

    popover(
        "flyout",
        "screen/danmaku",
        Side::Top,
        Align::Center,
        content,
        Gallery::close,
    )
}
