use rune::{El, TextEdit, text_input};

use crate::theme;

/// 输入框的高度
const HEIGHT: f32 = 34.0;

/// 选中文字的底色不透明度
const SELECTION_OPACITY: f32 = 0.25;

/// 单行输入框, 粘贴时去掉换行
///
/// `label` 给读屏软件用, 也作为占位文字
///
/// 至少要用 [`El::on_edit`] 指定状态; 字数上限用 [`El::max_len`], 回车提交用 [`El::on_submit`], 输入法正在选字时不会触发
pub fn text_field(key: impl Into<String>, label: &str, edit: &TextEdit) -> El {
    text_input(edit, theme::TEXT)
        .key(key)
        .single_line()
        .label(label)
        .placeholder(label, theme::FAINT)
        .color(theme::FOREGROUND)
        .caret(
            theme::FOREGROUND,
            theme::FOREGROUND.alpha(SELECTION_OPACITY),
        )
        .without_field_menu()
        .h(HEIGHT)
        .px(10.0)
        .align_y(rune::Align::Center)
        .border(1.0, theme::BORDER)
        .focus_border(theme::FAINT)
        .radius(theme::RADIUS)
}

#[cfg(test)]
mod tests;
