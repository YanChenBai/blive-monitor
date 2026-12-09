use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};

use super::*;

/// 最多叠两个模态框, 状态表示各自是否打开
fn view(state: &[bool; 2], _: &mut Cx<[bool; 2]>) -> El {
    col()
        .size(600.0, 400.0)
        .children(
            state[0]
                .then(|| {
                    modal(
                        "parent",
                        "上一步",
                        text("内容"),
                        |s: &mut [bool; 2]| s[0] = false,
                    )
                })
                .into_iter()
                .flatten(),
        )
        .children(
            state[1]
                .then(|| {
                    modal("child", "确认", text("内容"), |s: &mut [bool; 2]| {
                        s[1] = false;
                    })
                })
                .into_iter()
                .flatten(),
        )
}

/// 叠了两个时, Esc 每次只关闭最上面的一个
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

/// 叠了两个时, 点击遮罩每次只关闭最上面的一个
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

/// 左上角一个按钮, 点了从按下的位置打开模态框
fn origin_view(state: &Option<Origin>, _: &mut Cx<Option<Origin>>) -> El {
    let button =
        el().key("open")
            .size(40.0, 40.0)
            .on_press_tx(|state: &mut Option<Origin>, tx: &mut Tx| {
                let point = tx
                    .press_point()
                    .map(|point| [point.window_x, point.window_y]);
                *state =
                    Some(point.map_or(Origin::CENTER, |point| Origin::at(point, (600.0, 400.0))));
            });
    let modal = state.map(|origin| {
        modal_from(
            "panel",
            "标题",
            text("内容"),
            origin,
            |state: &mut Option<Origin>| {
                *state = None;
            },
        )
    });

    col()
        .size(600.0, 400.0)
        .child(button)
        .children(modal.into_iter().flatten())
}

/// 刚打开时模态框比最终小, 并且靠近按下的位置
#[test]
fn modal_grows_from_the_press_point() {
    let mut runtime = Runtime::new(None, origin_view, (600.0, 400.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime.pointer_down(20.0, 20.0);
    runtime.pointer_up(20.0, 20.0);
    runtime.frame(0.016);
    runtime.frame(0.032);

    let panel = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("panel"))
        .unwrap();
    let center_x = panel.rect[0] + panel.rect[2] / 2.0;
    assert!(panel.scale < 0.95);
    assert!(center_x < 300.0);
}
