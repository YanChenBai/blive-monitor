use rune::{Env, Mods, Runtime};

use super::*;
use crate::library::tests::room;

fn runtime() -> Runtime<MainWindow> {
    let mut runtime = Runtime::new(MainWindow::new(), view, INITIAL_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);

    runtime
}

fn press(runtime: &mut Runtime<MainWindow>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    runtime.frame(0.0);
}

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
