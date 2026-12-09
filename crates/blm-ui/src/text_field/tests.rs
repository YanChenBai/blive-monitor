use rune::{Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, TextEdit, col};

use super::*;
use crate::modal;

/// 输入框的内容, 以及它触发过的操作
#[derive(Default)]
struct State {
    edit: TextEdit,
    submitted: usize,
    closed: bool,
}

/// 模态框里的输入框, 用来检查按键有没有漏出去
fn view(state: &State, _: &mut Cx<State>) -> El {
    let input = text_field("field", "文字", &state.edit)
        .max_len(8)
        .on_edit(|s: &mut State| &mut s.edit)
        .on_submit(|s: &mut State, _| s.submitted += 1);
    let dialog = (!state.closed).then(|| {
        modal("dialog", "编辑", input, |s: &mut State| {
            s.closed = true;
        })
    });

    col().children(dialog.into_iter().flatten())
}

/// 输入框已经获得焦点的界面
fn runtime() -> Runtime<State> {
    let mut runtime = Runtime::new(State::default(), view, (600.0, 400.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime.settle_all();
    runtime.frame(0.0);
    let (x, y) = runtime.find("field").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    runtime
}

/// 粘贴超过字数上限时, 不会把一个表情截成两半
#[test]
fn paste_limit_preserves_whole_emoji() {
    let mut runtime = runtime();
    runtime.paste("👨‍👩‍👧‍👦你我");
    runtime.frame(0.0);
    assert_eq!(runtime.state.edit.text, "👨‍👩‍👧‍👦你");
}

#[test]
fn paste_drops_line_breaks() {
    let mut runtime = runtime();
    runtime.paste("你\r\n好");
    runtime.frame(0.0);
    assert_eq!(runtime.state.edit.text, "你好");
}

/// 输入法上屏的内容超过上限时, 也不会截断表情
#[test]
fn ime_commit_does_not_cut_an_emoji() {
    let mut runtime = runtime();
    runtime.ime(Ime::Commit("一二三四五六👩‍💻".into()));
    runtime.frame(0.0);
    assert_eq!(runtime.state.edit.text, "一二三四五六");
}

/// 输入法选字时按回车只确认选字
#[test]
fn enter_during_composition_does_not_submit() {
    let mut runtime = runtime();
    runtime.ime(Ime::Preedit("ni".into(), Some((2, 2)), Vec::new()));
    runtime.frame(0.0);
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(0.0);
    assert_eq!(runtime.state.submitted, 0);

    runtime.ime(Ime::Commit("你".into()));
    runtime.frame(0.0);
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(0.0);
    assert_eq!(runtime.state.submitted, 1);
}

/// 输入法选字时按 Esc 只取消选字
#[test]
fn escape_during_composition_does_not_close_modal() {
    let mut runtime = runtime();
    runtime.ime(Ime::Preedit("ni".into(), Some((2, 2)), Vec::new()));
    runtime.frame(0.0);
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(0.0);
    assert!(!runtime.state.closed);
}
