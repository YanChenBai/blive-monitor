//! 验证模态框的事件由最上层接收。

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col, text};

use super::*;

fn view(state: &[bool; 2], _: &mut Cx<[bool; 2]>) -> El {
    col()
        .size(600.0, 400.0)
        .children(state[0].then(|| {
            modal(
                "parent",
                "上一步",
                text("内容"),
                |s: &mut [bool; 2]| s[0] = false,
            )
        }))
        .children(state[1].then(|| {
            modal("child", "确认", text("内容"), |s: &mut [bool; 2]| {
                s[1] = false;
            })
        }))
}

#[test]
fn escape_closes_only_topmost_modal() {
    let mut runtime = Runtime::new([true, true], view, (600.0, 400.0), Env::new(true, 1.0));
    runtime.frame(0.0);

    for expected in [[true, false], [false, false]] {
        runtime.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        runtime.frame(0.0);
        assert_eq!(runtime.state, expected);
    }
}

#[test]
fn clicking_scrim_closes_only_topmost_modal() {
    let mut runtime = Runtime::new([true, true], view, (600.0, 400.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime.settle_all();
    runtime.frame(0.0);
    runtime.pointer_down(4.0, 4.0);
    runtime.pointer_up(4.0, 4.0);
    runtime.frame(0.0);
    assert_eq!(runtime.state, [true, false]);
}
