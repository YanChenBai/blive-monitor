use blm_ui::{Origin, Slider, icon_button, icons, modal_content_width, modal_from, theme};
use rune::{El, col, el, icon, row, text};

use super::flyout::rounded;
use super::{MainWindow, Overlay, lives_mut};
use crate::live::{Live, MasterVolume};

/// 一条推子占的宽度
const STRIP_WIDTH: f32 = 84.0;

/// 推子的长度
const SLIDER_LENGTH: f32 = 130.0;

/// 头像的大小
const AVATAR: f32 = 32.0;

/// 静音时名字和推子的不透明度
const MUTED_OPACITY: f32 = 0.4;

impl MainWindow {
    /// 打开调音台
    pub(super) fn open_mixer(&mut self) {
        self.flyout.close();
        self.overlay = Some(Overlay::Mixer);
        self.modal_origin = Origin::CENTER;
    }

    /// 修改总音量, 并用到所有直播
    pub(super) fn change_master(&mut self, change: impl FnOnce(&mut MasterVolume)) {
        change(&mut self.master);

        for live in lives_mut(&mut self.panes, &mut self.popouts) {
            live.set_master(self.master);
        }
    }
}

/// 生成调音台, 总音量固定在左边, 其余放不下时横向滚动
pub(super) fn view(window: &MainWindow) -> [El; 2] {
    // 窗格里的按位置排, 独立窗口里的排在后面
    let in_panes = window
        .panes
        .reading_order()
        .into_iter()
        .filter_map(|pane| window.panes.get(pane));
    let in_popouts = window.popouts.iter().map(|popout| &popout.live);
    let lives = in_panes
        .chain(in_popouts)
        .map(|live| live_strip(window, live));
    let lives = row()
        .key("mixer/lives")
        .min_w(0.0)
        .shrink()
        .scroll_x()
        .scroll_x_wheel(true)
        .child(row().children(lives));
    let separator = (!window.panes.is_empty()).then(|| el().w(1.0).fill(theme::HOVER_FILL));

    // 直播多时比窗口宽, 限制在窗口里, 多出来的直播横向滚动
    let content = row()
        .min_w(0.0)
        .max_w(modal_content_width(window.size.0))
        .gap(8.0)
        .items_stretch()
        .child(master_strip(window.master))
        .children(separator)
        .child(lives);

    modal_from(
        "mixer",
        "调音台",
        content,
        window.modal_origin,
        MainWindow::close_overlay,
    )
}

/// 总音量
fn master_strip(master: MasterVolume) -> El {
    let picture = el()
        .size(AVATAR, AVATAR)
        .center()
        .child(icon(&icons::MIXER, theme::ICON).color(theme::FOREGROUND));
    let slider =
        slider("mixer/master", "总音量", master.level()).build(|window: &mut MainWindow, value| {
            window.change_master(|master| master.set(rounded(value)));
        });
    let mute = mute_button("mixer/master/mute", "总音量", master.level())
        .on_press(|window: &mut MainWindow| window.change_master(MasterVolume::toggle_muted));

    strip("总音量", master.level(), [picture, slider, mute])
}

/// 一个直播的音量
fn live_strip(window: &MainWindow, live: &Live) -> El {
    let live_id = live.id;
    // 还没有获取到直播间信息时用房间号代替名字
    let (name, picture) = match &live.room {
        Some(room) => (room.name.clone(), window.avatar(room, AVATAR)),
        None => (live.room_id.to_string(), el().size(AVATAR, AVATAR)),
    };
    let key = format!("mixer/{}", live.id.0);
    let slider = slider(&key, &name, live.volume()).build(move |window: &mut MainWindow, value| {
        window.with_live(live_id, |live, _| live.set_volume(rounded(value)));
    });
    let mute = mute_button(&format!("{key}/mute"), &name, live.volume()).on_press(
        move |window: &mut MainWindow| window.with_live(live_id, |live, _| live.toggle_muted()),
    );

    strip(&name, live.volume(), [picture, slider, mute])
}

/// 竖向的推子
fn slider(key: &str, name: &str, volume: u8) -> Slider {
    Slider::new(key, format!("{name}的音量"), f32::from(volume))
        .length(SLIDER_LENGTH)
        .vertical()
}

/// 静音按钮, 图标显示现在的状态
fn mute_button(key: &str, name: &str, volume: u8) -> El {
    let (glyph, action) = if volume == 0 {
        (&icons::VOLUME_OFF, "取消静音")
    } else {
        (&icons::VOLUME, "静音")
    };

    icon_button(key, glyph, &format!("{action}：{name}"))
}

/// 一条推子, 从上到下是头像, 名字, 数字, 推子和静音按钮
fn strip(name: &str, volume: u8, [picture, slider, mute]: [El; 3]) -> El {
    let opacity = if volume == 0 { MUTED_OPACITY } else { 1.0 };
    let name = text(name)
        .font(theme::TEXT_SMALL)
        .color(theme::FOREGROUND)
        .truncate()
        .max_w(STRIP_WIDTH - 8.0)
        .opacity(opacity);
    let number = text(volume.to_string())
        .font(theme::TEXT_STRONG)
        .color(theme::FOREGROUND)
        .opacity(opacity);

    col()
        .w(STRIP_WIDTH)
        .items_center()
        .gap(8.0)
        .py(8.0)
        .child(picture)
        .child(name)
        .child(number)
        .child(slider.opacity(opacity))
        .child(mute)
}
