use blm_layout::PaneId;
use blm_ui::{capsule_button, icons, theme};
use rune::{Color, Cursor, El, SurfaceFit, col, el, icon, row, text};

use super::rearrange::Gesture;
use super::search::Purpose;
use super::{MainWindow, Overlay, PANE_GAP, TITLEBAR_HEIGHT, caption, controls, rearrange};
use crate::live::{Live, Playback};

/// 主播头像的大小
const AVATAR: f32 = 24.0;

/// 名字后面渐变的不透明度
const SHADE: f32 = 0.75;

/// 空窗格里加号的大小
const EMPTY_ICON: f32 = 24.0;

/// 正在拖动的窗格留在原处的画面
const DRAGGED_OPACITY: f32 = 0.4;

/// 窗格在窗格页里的位置, 单位是逻辑像素
#[derive(Clone, Copy)]
struct Frame {
    /// 左边缘
    x: f32,

    /// 上边缘
    y: f32,

    /// 宽度
    width: f32,

    /// 高度
    height: f32,
}

/// 生成窗格, 标识不存在时返回 `None`
///
/// `size` 是窗格页的宽高
pub(super) fn view(window: &MainWindow, pane: PaneId, size: (f32, f32)) -> Option<El> {
    let is_solo = window.panes.solo() == Some(pane);
    let frame = if is_solo {
        Frame {
            x: 0.0,
            y: 0.0,
            width: size.0,
            height: size.1,
        }
    } else {
        frame(window, pane, size)?
    };

    let is_dragged = matches!(window.gesture, Some(Gesture::Move { source, .. }) if source == pane);
    let content = match window.panes.get(pane) {
        Some(live) if window.is_popped(live.id) => popped_view(live),
        Some(live) => live_view(window, pane, live, frame, size.0),
        None => empty_view(pane),
    };
    let titlebar = (frame.y < 1.0).then(|| {
        el().pin(Some(0.0), Some(0.0), Some(0.0), None)
            .h(TITLEBAR_HEIGHT)
            .window_drag()
    });

    let element = content
        .absolute(frame.x, frame.y)
        .size(frame.width, frame.height)
        .clip_rounded(0.0)
        .frame_motion(theme::PANE)
        .paint_order(i16::from(is_solo))
        .opacity(if is_dragged { DRAGGED_OPACITY } else { 1.0 })
        .opacity_motion(theme::HOVER)
        .on_secondary_press(move |window: &mut MainWindow, point, _| {
            window.flyout.close();
            window.overlay = Some(Overlay::PaneMenu {
                pane,
                x: point.x,
                y: point.y,
            });
        })
        .children(titlebar);

    Some(element)
}

/// 窗格在窗格页里的位置, 已经去掉窗格之间的缝
fn frame(window: &MainWindow, pane: PaneId, size: (f32, f32)) -> Option<Frame> {
    let rect = window.panes.layout().rect(pane)?;
    // 只在内侧留缝, 贴着窗口边缘的一侧不留
    let inset = |start: f32, length: f32, total: f32| {
        let from = if start > 0.001 { PANE_GAP / 2.0 } else { 0.0 };
        let to = if start + length < 0.999 {
            PANE_GAP / 2.0
        } else {
            0.0
        };

        (start * total + from, length * total - from - to)
    };
    let (x, width) = inset(rect.x, rect.width, size.0);
    let (y, height) = inset(rect.y, rect.height, size.1);

    Some(Frame {
        x,
        y,
        width,
        height,
    })
}

/// 空窗格, 点击后搜索
fn empty_view(pane: PaneId) -> El {
    col()
        .key(format!("empty/{pane:?}"))
        .role("button")
        .label("添加直播")
        .focusable(true)
        .press_on_return()
        .center()
        .fill(theme::BACKGROUND)
        .cursor(Cursor::Pointer)
        .on_press(move |window: &mut MainWindow| window.open_search(Purpose::Add(Some(pane))))
        .child(icon(&icons::PLUS, EMPTY_ICON).color(theme::FAINT))
}

/// 直播在独立窗口里播放, 窗格留着位置, 关掉独立窗口后放回来
fn popped_view(live: &Live) -> El {
    let id = live.id;
    let name = live.room.as_ref().map_or("直播", |room| room.name.as_str());

    col()
        .key(format!("popped/{}", id.0))
        .center()
        .gap(12.0)
        .fill(theme::BACKGROUND)
        .child(icon(&icons::EXTERNAL, EMPTY_ICON).color(theme::FAINT))
        .child(
            text(format!("{name} 在独立窗口中播放"))
                .font(theme::TEXT)
                .color(theme::MUTED)
                .truncate()
                .px(16.0),
        )
        .child(
            capsule_button(format!("popped/{}/back", id.0), "放回窗格")
                .on_press(move |window: &mut MainWindow| window.bring_back(id)),
        )
}

/// 有直播的窗格, 包括画面上的所有控件
fn live_view(window: &MainWindow, pane: PaneId, live: &Live, frame: Frame, page_width: f32) -> El {
    let reserved = if window.is_near_top {
        (
            covered_by_pages(frame),
            covered_by_caption(frame, page_width),
        )
    } else {
        (0.0, 0.0)
    };

    live_layers(window, pane, live, frame.width, reserved)
        .on_double_press(move |window: &mut MainWindow| window.panes.toggle_solo(pane))
        .on_drag(move |window: &mut MainWindow, drag, tx| {
            rearrange::handle_drag(window, pane, drag, tx);
        })
}

/// 画面, 弹幕, 名字, 播放状态和控制条, 窗格和独立窗口共用
///
/// `width` 是所在区域的宽度; `reserved` 是名字左右两边给顶部胶囊让出的宽度
pub(super) fn live_layers(
    window: &MainWindow,
    pane: PaneId,
    live: &Live,
    width: f32,
    reserved: (f32, f32),
) -> El {
    let picture = live.surface().map(|surface| {
        el().key("picture")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .native_surface(surface, SurfaceFit::Fit)
    });
    let danmaku = el()
        .key("danmaku")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .children(live.danmaku.view(window.pictures.as_ref()));

    el().key(format!("live/{}", live.id.0))
        .fill(Color::BLACK)
        .hover_group_shared(hover_group(pane))
        .on_hover_change(move |window: &mut MainWindow, is_inside, tx| {
            if is_inside {
                window.hovered = Some(pane);
                tx.request_poll();
            } else if window.hovered == Some(pane) {
                window.hovered = None;
            }
        })
        .on_layout_tx(move |window: &mut MainWindow, [_, _, width, height], tx| {
            let scale = tx.scale();
            window.with_live(pane, |live, services| {
                live.danmaku.resize(width, height);
                live.resize(pixels(width, scale), pixels(height, scale), services);
            });
        })
        .children(picture)
        .child(danmaku)
        .child(info_view(window, live, reserved))
        .children(status_view(&live.playback))
        .child(controls::view(window, pane, live, width))
}

/// 窗格和它弹出的面板共用一个悬停状态, 鼠标移到面板上时控件不消失
pub(super) fn hover_group(pane: PaneId) -> String {
    format!("pane/{pane:?}")
}

/// 左上角的换页胶囊盖住窗格顶部多宽, 从窗格左边缘算到胶囊右边缘
///
/// 不在第一行, 或者在胶囊右边时为 0
fn covered_by_pages(frame: Frame) -> f32 {
    if frame.y >= 1.0 {
        return 0.0;
    }

    (caption::pages_right() - frame.x).clamp(0.0, frame.width)
}

/// 顶部胶囊盖住窗格顶部多宽, 从胶囊左边缘算到窗格右边缘
///
/// 名字从左往右排, 所以只要右边让出这么多; 不在第一行或者横向没有重叠时为 0
fn covered_by_caption(frame: Frame, page_width: f32) -> f32 {
    let (left, right) = caption::span(page_width);
    let frame_right = frame.x + frame.width;
    if frame.y >= 1.0 || frame_right <= left || frame.x >= right {
        return 0.0;
    }

    (frame_right - left).min(frame.width)
}

/// 顶部的主播头像, 名字和标题, 鼠标在窗格上时显示
///
/// `reserved` 是左右两边给顶部胶囊让出的宽度
fn info_view(window: &MainWindow, live: &Live, (left, right): (f32, f32)) -> El {
    let Some(room) = &live.room else {
        return el();
    };

    row()
        .key("info")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .center_y()
        .gap(8.0)
        .pl(10.0 + left)
        .pr(10.0 + right)
        .pt(8.0)
        .pb(20.0)
        .gradient(Color::BLACK.alpha(SHADE), Color::TRANSPARENT)
        .group_opacity(
            0.0,
            if window.auto_hide.is_hidden() {
                0.0
            } else {
                1.0
            },
        )
        .hover_motion(theme::ENTER, theme::EXIT)
        .opacity_motion(theme::ENTER)
        .child(window.avatar(room, AVATAR))
        .child(
            text(room.name.as_str())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .nowrap(),
        )
        .child(
            text(room.title.as_str())
                .font(theme::TEXT_SMALL)
                .color(theme::FOCUS)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
}

/// 盖在画面上的播放状态, 正常播放时没有
fn status_view(playback: &Playback) -> Option<El> {
    let (title, detail) = match playback {
        Playback::Playing => return None,
        Playback::Loading => ("正在加载", None),
        Playback::Paused => ("已暂停", None),
        Playback::Offline => ("未开播", None),
        Playback::Reconnecting(reason) => ("正在重连", Some(reason.as_str())),
    };
    let detail = detail.map(|detail| {
        text(detail)
            .font(theme::TEXT_SMALL)
            .color(theme::FAINT)
            .truncate()
    });

    Some(
        col()
            .key("status")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .gap(4.0)
            .px(16.0)
            .fill(theme::BACKGROUND.alpha(0.6))
            .child(text(title).font(theme::TEXT).color(theme::MUTED))
            .children(detail),
    )
}

/// 逻辑像素换成物理像素
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "先限制为非负数，窗口尺寸远小于 u32 的上限"
)]
fn pixels(points: f32, scale: f32) -> u32 {
    (points * scale).round().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 第一行的窗格, 宽 400
    fn top(x: f32) -> Frame {
        Frame {
            x,
            y: 0.0,
            width: 400.0,
            height: 300.0,
        }
    }

    #[test]
    fn pane_left_of_the_caption_keeps_its_full_width() {
        assert_eq!(covered_by_caption(top(0.0), 1600.0), 0.0);
    }

    #[test]
    fn pane_under_the_caption_gives_way_from_its_left_edge() {
        let (left, _) = caption::span(1600.0);
        assert_eq!(covered_by_caption(top(1200.0), 1600.0), 1600.0 - left);
    }

    #[test]
    fn pane_below_the_first_row_is_not_covered() {
        let frame = Frame {
            y: 300.0,
            ..top(1200.0)
        };
        assert_eq!(covered_by_caption(frame, 1600.0), 0.0);
    }
}
