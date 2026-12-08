//! 用真实的键盘、滚轮和拖动路径验证数值更新。

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, WheelEvent, col};

use super::*;

struct State(f32);

fn view(state: &State, _: &mut Cx<State>) -> El {
    col().child(
        Slider::new("level", "数值", state.0)
            .range(0.0..=9.0)
            .step(3.0)
            .build(|s: &mut State, value| s.0 = value),
    )
}

fn runtime(value: f32) -> Runtime<State> {
    let mut runtime = Runtime::new(State(value), view, (260.0, 100.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

#[test]
fn arrow_keys_step_and_reach_both_ends() {
    let mut runtime = runtime(6.0);
    for key in [Key::Tab, Key::Right] {
        runtime.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        runtime.frame(0.0);
    }
    assert_eq!(runtime.state.0, 9.0);

    for expected in [6.0, 3.0, 0.0, 0.0] {
        runtime.key(KeyEvent {
            key: Key::Left,
            mods: Mods::default(),
        });
        runtime.frame(0.0);
        assert_eq!(runtime.state.0, expected);
    }
}

#[test]
fn dragging_past_track_clamps_to_maximum() {
    let mut runtime = runtime(0.0);
    runtime.pointer_down(8.0, 8.0);
    runtime.pointer_move(230.0, 8.0);
    runtime.pointer_up(230.0, 8.0);
    runtime.frame(0.0);
    assert_eq!(runtime.state.0, 9.0);
}

#[test]
fn wheel_up_advances_one_step() {
    let mut runtime = runtime(3.0);
    runtime.wheel_event(WheelEvent::new(0.0, 40.0).at(8.0, 8.0));
    runtime.frame(0.0);
    assert_eq!(runtime.state.0, 6.0);
}
