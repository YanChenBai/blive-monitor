use rune::{El, Transition, col, el, row, spacer, text};

use crate::glass::{Glass, glass};
use crate::{icon_button, icons, theme};

/// 模态框和窗口边缘至少保留的距离
const WINDOW_MARGIN: f32 = 16.0;

/// 模态框刚弹出时的大小比例, 从点击的位置长出来
const POP_SCALE: f32 = 0.6;

/// 模态框的内边距, 让里面圆角为 [`theme::RADIUS`] 的元素和模态框的角同心
const PADDING: f32 = theme::RADIUS_MODAL - theme::RADIUS;

/// 遮罩后面的画面模糊多少, 让模态框更突出
const SCRIM_BLUR: f32 = 6.0;

/// 模态框从哪里弹出来
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Origin {
    /// 相对窗口中心的位置
    offset: [f32; 2],
}

impl Origin {
    /// 从窗口中间弹出, 用于快捷键打开等没有点击位置的情况
    pub const CENTER: Self = Self { offset: [0.0, 0.0] };

    /// 从窗口里的这一点弹出, 通常是按下按钮的位置
    ///
    /// `window` 是窗口的宽高
    #[must_use]
    pub fn at(point: [f32; 2], window: (f32, f32)) -> Self {
        Self {
            offset: [point[0] - window.0 / 2.0, point[1] - window.1 / 2.0],
        }
    }

    /// 从这里缩放出来的动画
    ///
    /// 以中心缩放再平移 `offset × (1 - 比例)`, 等于以这一点为中心缩放
    fn transition(self) -> Transition {
        let [x, y] = self.offset.map(|offset| offset * (1.0 - POP_SCALE));

        Transition::scale(POP_SCALE)
            .allow_small_scale()
            .combined(Transition::offset(x, y))
    }
}

/// 带标题和关闭按钮的模态框, 从窗口中间弹出
///
/// 点外面, 按 Esc 或点关闭按钮时调用 `close`
///
/// 返回遮罩和模态框两个元素, 要挂在窗口的最外层; 同时有多个时, 只有最后一个响应操作
pub fn modal<S: 'static>(
    key: &str,
    title: &str,
    content: El,
    close: impl Fn(&mut S) + Clone + 'static,
) -> [El; 2] {
    modal_from(key, title, content, Origin::CENTER, close)
}

/// 和 [`modal`] 一样, 但从 `origin` 弹出
pub fn modal_from<S: 'static>(
    key: &str,
    title: &str,
    content: El,
    origin: Origin,
    close: impl Fn(&mut S) + Clone + 'static,
) -> [El; 2] {
    let close_button =
        icon_button(format!("{key}/close"), &icons::CLOSE, "关闭").on_press(close.clone());
    // 标题和列表项里的文字对齐
    let header = row()
        .pl(10.0)
        .center_y()
        .child(text(title).font(theme::TEXT_TITLE).color(theme::FOREGROUND))
        .child(spacer())
        .child(close_button);
    let body = col()
        .padding(PADDING)
        .gap(12.0)
        .child(header)
        .child(content);

    modal_surface_from(key, title, body, origin, close)
}

/// 窗口宽 `window_width` 时, [`modal`] 和 [`modal_from`] 的内容最多多宽
///
/// 模态框按内容决定宽度, 不会自己缩到窗口里, 内容可能很宽时要用它限制
#[must_use]
pub fn modal_content_width(window_width: f32) -> f32 {
    (modal_surface_width(window_width) - PADDING * 2.0).max(0.0)
}

/// 窗口宽 `window_width` 时, [`modal_surface`] 的内容最多多宽
#[must_use]
pub fn modal_surface_width(window_width: f32) -> f32 {
    (window_width - WINDOW_MARGIN * 2.0).max(0.0)
}

/// 没有标题栏的模态框, 用于搜索等自己决定内部布局的界面, 从窗口中间弹出
///
/// `label` 给读屏软件用
pub fn modal_surface<S: 'static>(
    key: &str,
    label: &str,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> [El; 2] {
    modal_surface_from(key, label, content, Origin::CENTER, close)
}

/// 和 [`modal_surface`] 一样, 但从 `origin` 弹出
pub fn modal_surface_from<S: 'static>(
    key: &str,
    label: &str,
    content: El,
    origin: Origin,
    close: impl Fn(&mut S) + 'static,
) -> [El; 2] {
    let panel = col()
        .key(key)
        .role("dialog")
        .label(label)
        .radius(theme::RADIUS_MODAL)
        .clip_rounded(theme::RADIUS_MODAL)
        .modal(true, close)
        .child(content);

    let scrim = el()
        .key(format!("{key}/scrim"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .backdrop_blur(SCRIM_BLUR)
        .fill(theme::SCRIM)
        .transition(Transition::opacity())
        .transition_motion(theme::ENTER, theme::EXIT);

    // 和遮罩并列而不是放在遮罩里: 和父元素一起出现的元素只跟着父元素淡入,
    // 自己的出现动画不播放. 这一层透明并铺满窗口, 缩放它就是把模态框从按下的位置放大
    let layer = col()
        .key(format!("{key}/layer"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .padding(WINDOW_MARGIN)
        .center()
        .transition(origin.transition())
        .transition_motion(theme::POP, theme::EXIT)
        .child(glass(panel, Glass::Thick));

    [scrim, layer]
}

#[cfg(test)]
mod tests;
