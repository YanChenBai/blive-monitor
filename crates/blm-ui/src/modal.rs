use rune::{El, Transition, col, row, spacer, text};

use crate::{icon_button, icons, theme};

/// 模态框和窗口边缘至少保留的距离
const WINDOW_MARGIN: f32 = 16.0;

/// 带标题和关闭按钮的模态框
///
/// 点外面, 按 Esc 或点关闭按钮时调用 `close`
///
/// 返回值要挂在窗口的最外层; 同时有多个时, 只有最后一个响应操作
pub fn modal<S: 'static>(
    key: &str,
    title: &str,
    content: El,
    close: impl Fn(&mut S) + Clone + 'static,
) -> El {
    let close_button =
        icon_button(format!("{key}/close"), &icons::CLOSE, "关闭").on_press(close.clone());
    let header = row()
        .center_y()
        .child(text(title).font(theme::TEXT_TITLE).color(theme::FOREGROUND))
        .child(spacer())
        .child(close_button);
    let body = col().padding(16.0).gap(14.0).child(header).child(content);

    modal_surface(key, title, body, close)
}

/// 没有标题栏的模态框, 用于搜索等自己决定内部布局的界面
///
/// `label` 给读屏软件用
pub fn modal_surface<S: 'static>(
    key: &str,
    label: &str,
    content: El,
    close: impl Fn(&mut S) + 'static,
) -> El {
    let panel = col()
        .key(key)
        .role("dialog")
        .label(label)
        .fill(theme::BACKGROUND)
        .border(1.0, theme::BORDER)
        .radius(theme::RADIUS_MODAL)
        .clip_rounded(theme::RADIUS_MODAL)
        .shadow(24.0, 64.0, theme::SHADOW)
        .modal(true, close)
        .child(content);

    col()
        .key(format!("{key}/scrim"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .padding(WINDOW_MARGIN)
        .center()
        .fill(theme::SCRIM)
        .transition(Transition::opacity())
        .transition_motion(theme::ENTER, theme::EXIT)
        .child(panel)
}

#[cfg(test)]
mod tests;
