use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, WheelEvent, col};

use super::*;

/// 滑条的当前数值
struct State(f32);

/// 一个横向滑条
fn view(state: &State, _: &mut Cx<State>) -> El {
    col().child(
        Slider::new("level", "数值", state.0)
            .range(0.0..=9.0)
            .step(3.0)
            .build(|s: &mut State, value| s.0 = value),
    )
}

/// 从指定数值开始的界面
fn runtime(value: f32) -> Runtime<State> {
    let mut runtime = Runtime::new(State(value), view, (260.0, 100.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

/// 方向键每次改变一步, 到两端后停住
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
