use rune::{Align, Cx, El, Env, Runtime, Side, el};

use super::*;

/// 把弹层固定在指定位置的锚点旁边
fn view(state: &([f32; 2], Side), _: &mut Cx<([f32; 2], Side)>) -> El {
    let ([x, y], side) = *state;
    el().size(300.0, 220.0)
        .child(el().key("anchor").absolute(x, y).size(20.0, 20.0))
        .child(popover(
            "popup",
            "anchor",
            side,
            Align::Start,
            el().size(100.0, 60.0),
            |_: &mut ([f32; 2], Side)| {},
        ))
}

/// 那一侧放不下时, 弹层翻到另一侧
#[test]
fn popover_flips_at_each_window_edge() {
    let cases = [
        ([0.0, 80.0], Side::Left),
        ([280.0, 80.0], Side::Right),
        ([120.0, 0.0], Side::Top),
        ([120.0, 200.0], Side::Bottom),
    ];

    for (anchor, side) in cases {
        let mut runtime = Runtime::new((anchor, side), view, (300.0, 220.0), Env::new(true, 1.0));
        runtime.frame(0.0);
        runtime.settle_all();
        runtime.frame(0.0);

        let info = runtime
            .elements()
            .into_iter()
            .find(|item| item.key.as_deref() == Some("popup"));
        let [x, y, width, height] = info.expect("弹层已挂载").rect;
        assert!(x >= 0.0 && y >= 0.0 && x + width <= 300.0 && y + height <= 220.0);
        assert!(match side {
            Side::Left => x >= anchor[0] + 20.0,
            Side::Right => x + width <= anchor[0],
            Side::Top => y >= anchor[1] + 20.0,
            Side::Bottom => y + height <= anchor[1],
        });
    }
}
