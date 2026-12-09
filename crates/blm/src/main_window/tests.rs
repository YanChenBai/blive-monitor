use rune::{Env, Mods, Runtime};

use super::*;
use crate::library::tests::room;

/// 没有直播的默认窗口
fn runtime() -> Runtime<MainWindow> {
    let mut runtime = Runtime::new(MainWindow::new(), view, INITIAL_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);

    runtime
}

/// 按一个键并刷新界面
fn press(runtime: &mut Runtime<MainWindow>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    runtime.frame(0.0);
}

/// 布局里第一个窗格
fn first_pane(runtime: &Runtime<MainWindow>) -> PaneId {
    runtime.state.panes.layout().panes()[0].id()
}

#[test]
fn clicking_an_empty_pane_searches_for_that_pane() {
    let mut runtime = runtime();
    runtime.pointer_down(100.0, 200.0);
    runtime.pointer_up(100.0, 200.0);
    runtime.frame(0.0);
    assert_eq!(runtime.state.overlay, Some(Overlay::Search));
}

#[test]
fn escape_closes_search_without_changing_the_layout() {
    let mut runtime = runtime();
    runtime.state.open_search(Purpose::Add(None));
    runtime.frame(0.0);
    let layout = runtime.state.panes.layout().clone();
    press(&mut runtime, Key::Escape);
    assert_eq!(runtime.state.overlay, None);
    assert_eq!(*runtime.state.panes.layout(), layout);
}

/// 选中结果后按回车, 搜索框会关闭
#[test]
fn enter_plays_the_selected_result() {
    let mut runtime = runtime();
    runtime.state.library.insert(room(1, "甲"));
    runtime.state.open_search(Purpose::Add(None));
    runtime.frame(0.0);
    press(&mut runtime, Key::Enter);
    assert_eq!(runtime.state.overlay, None);
}

#[test]
fn right_click_opens_the_menu_of_that_pane() {
    let mut runtime = runtime();
    let pane = first_pane(&runtime);
    runtime.secondary_down(100.0, 200.0);
    runtime.secondary_up(100.0, 200.0);
    runtime.frame(0.0);
    assert!(matches!(
        runtime.state.overlay,
        Some(Overlay::PaneMenu { pane: opened, .. }) if opened == pane
    ));
}

/// 从一点拖到另一点并松手, 中间分几步移动
fn drag(runtime: &mut Runtime<MainWindow>, from: (f32, f32), to: (f32, f32)) {
    runtime.pointer_move(from.0, from.1);
    runtime.pointer_down(from.0, from.1);
    for step in [0.25, 0.5, 0.75, 1.0] {
        let x = from.0 + (to.0 - from.0) * step;
        let y = from.1 + (to.1 - from.1) * step;
        runtime.pointer_move(x, y);
        runtime.frame(0.016);
    }
    runtime.pointer_up(to.0, to.1);
    runtime.frame(0.016);
}

/// 第一个窗格占窗口的宽度
fn first_width(runtime: &Runtime<MainWindow>) -> f32 {
    let pane = first_pane(runtime);

    runtime.state.panes.layout().rect(pane).unwrap().width
}

/// 拖动分隔线会改变两侧窗格的大小
#[test]
fn dragging_a_divider_resizes_the_panes() {
    let mut runtime = runtime();
    drag(&mut runtime, (640.0, 200.0), (768.0, 200.0));
    assert!((first_width(&runtime) - 0.6).abs() < 0.001);
}

#[test]
fn dragging_a_divider_across_an_empty_pane_merges_it() {
    let mut runtime = runtime();
    drag(&mut runtime, (640.0, 200.0), (1270.0, 200.0));
    assert_eq!(runtime.state.panes.layout().panes().len(), 3);
}

/// 用保存的数据重新创建窗口, 得到的数据不变
#[test]
fn saved_layout_and_rooms_survive_a_restart() {
    let mut window = MainWindow::new();
    window.panes = Panes::new(Preset::Six);
    window.library.insert(Room {
        is_live: false,
        ..room(1, "甲")
    });
    window.toggle_on_top();
    let saved = window.snapshot();
    assert_eq!(MainWindow::from_saved(saved.clone()).snapshot(), saved);
}
