use rune::{Env, Mods, Runtime};

use super::*;
use crate::accounts::tests::{account, credential};
use crate::library::tests::room;
use crate::live::LiveSettings;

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

/// 第一行窗格里的一点, `x` 是占窗格页宽度的比例
fn on_page(runtime: &Runtime<MainWindow>, x: f32) -> (f32, f32) {
    let window = &runtime.state;

    (window.page_left() + x * window.page_size().0, 200.0)
}

/// 第一个窗格占窗格页的宽度
fn first_width(runtime: &Runtime<MainWindow>) -> f32 {
    let pane = first_pane(runtime);

    runtime.state.panes.layout().rect(pane).unwrap().width
}

/// 拖动分隔线会改变两侧窗格的大小
#[test]
fn dragging_a_divider_resizes_the_panes() {
    let mut runtime = runtime();
    let divider = on_page(&runtime, 0.5);
    let target = on_page(&runtime, 0.6);
    drag(&mut runtime, divider, target);
    assert!((first_width(&runtime) - 0.6).abs() < 0.001);
}

#[test]
fn dragging_a_divider_across_an_empty_pane_merges_it() {
    let mut runtime = runtime();
    let divider = on_page(&runtime, 0.5);
    drag(&mut runtime, divider, (1270.0, 200.0));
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
    window.change_master(|master| master.set(30));
    let saved = window.snapshot();
    assert_eq!(
        MainWindow::from_saved(saved.clone(), Vec::new()).snapshot(),
        saved
    );
}

/// 第一个窗格里有直播的窗口, 不联网
fn runtime_with_live() -> Runtime<MainWindow> {
    let mut window = MainWindow::new();
    let pane = window.panes.layout().panes()[0].id();
    let live = Live::new(LiveId(0), 1, LiveSettings::default(), Task::idle());
    window.panes.put(pane, live);

    let mut runtime = Runtime::new(window, view, INITIAL_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);

    runtime
}

/// 把鼠标移到一个位置并刷新界面
fn hover(runtime: &mut Runtime<MainWindow>, x: f32, y: f32) {
    runtime.pointer_move(x, y);
    runtime.frame(0.016);
}

/// 等动画结束后点一下, 并刷新界面
fn click(runtime: &mut Runtime<MainWindow>, x: f32, y: f32) {
    runtime.settle_all();
    runtime.frame(0.016);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.016);
}

/// 没有直播时功能栏固定显示, 窗格在它的右边
#[test]
fn rail_is_pinned_beside_empty_panes() {
    let runtime = runtime();
    let left = runtime.presented("page").map(|([x, ..], _)| x);
    assert!(runtime.find("rail").is_some());
    assert_eq!(left, Some(rail::WIDTH));
}

#[test]
fn rail_is_hidden_while_something_plays() {
    let runtime = runtime_with_live();
    assert!(runtime.find("rail").is_none());
}

#[test]
fn arrow_appears_only_near_the_left_edge() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 300.0, 200.0);
    assert!(runtime.find("rail-arrow").is_none());
    hover(&mut runtime, 30.0, 200.0);
    assert!(runtime.find("rail-arrow").is_some());
}

/// 箭头不能挡住窗格左下角的按钮
#[test]
fn arrow_stays_away_from_pane_controls() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 20.0, 340.0);
    assert!(runtime.find("rail-arrow").is_none());
}

/// 点箭头展开, 鼠标移开一段时间后收起
#[test]
fn rail_opens_from_the_arrow_and_closes_after_leaving() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 10.0, 200.0);
    hover(&mut runtime, 9.0, 200.0);
    click(&mut runtime, 9.0, 200.0);
    assert!(runtime.state.is_rail_floating());

    hover(&mut runtime, 400.0, 200.0);
    assert!(runtime.state.is_rail_floating());
    runtime.update_if(|window, tx| window.poll(tx.clock() + 1.0, tx));
    assert!(!runtime.state.is_rail_floating());
}

/// 点了箭头以后鼠标停在功能栏的位置, 它滑出来后不会自己收起, 仍然可以点搜索
#[test]
fn rail_stays_open_while_the_pointer_rests_on_it() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 10.0, 200.0);
    click(&mut runtime, 10.0, 200.0);
    // 功能栏还在滑出来时, 鼠标轻微移动, 这时下面还是窗格
    hover(&mut runtime, 12.0, 200.0);
    runtime.update_if(|window, tx| window.poll(tx.clock() + 1.0, tx));
    runtime.click("rail/search");
    assert_eq!(runtime.state.overlay, Some(Overlay::Search));
}

/// 按住箭头时鼠标轻微移动, 松手后仍然展开
#[test]
fn arrow_click_survives_a_small_move() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 10.0, 200.0);
    runtime.settle_all();
    runtime.frame(0.016);
    runtime.pointer_down(10.0, 200.0);
    hover(&mut runtime, 12.0, 202.0);
    runtime.pointer_up(12.0, 202.0);
    runtime.frame(0.016);
    assert!(runtime.state.is_rail_floating());
}

/// 移开后很快又移回来, 功能栏不收起
#[test]
fn rail_stays_open_when_the_pointer_returns() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 10.0, 200.0);
    click(&mut runtime, 10.0, 200.0);
    // 等功能栏完全滑出来
    runtime.settle_all();
    runtime.frame(0.016);

    hover(&mut runtime, 400.0, 200.0);
    hover(&mut runtime, 20.0, 200.0);
    runtime.update_if(|window, tx| window.poll(tx.clock() + 1.0, tx));
    assert!(runtime.state.is_rail_floating());
}

#[test]
fn escape_closes_the_rail() {
    let mut runtime = runtime_with_live();
    hover(&mut runtime, 10.0, 200.0);
    click(&mut runtime, 10.0, 200.0);
    let escape = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    runtime.update_if(|window, tx| window.handle_key(&escape, tx));
    assert!(!runtime.state.is_rail_floating());
}

#[test]
fn mixer_opens_from_the_rail() {
    let mut runtime = runtime();
    runtime.click("rail/mixer");
    assert_eq!(runtime.state.overlay, Some(Overlay::Mixer));
}

/// 总静音不改变直播自己的音量
#[test]
fn muting_the_master_keeps_each_volume() {
    let mut runtime = runtime_with_live();
    runtime.update(|window, _| window.open_mixer());
    runtime.frame(0.016);
    runtime.click("mixer/master/mute");

    let volumes: Vec<_> = runtime
        .state
        .panes
        .contents()
        .map(|(_, live)| live.volume())
        .collect();
    assert_eq!(runtime.state.master.level(), 0);
    assert_eq!(volumes, [LiveSettings::default().volume]);
}

/// 在测试窗口里登录一个账号, 不打开登录窗口
fn sign_in(runtime: &mut Runtime<MainWindow>, user_id: u64) {
    runtime.update(|window, tx| {
        let reserved = window.accounts.reserve();
        let result = LoginResult::Succeeded {
            account: account(user_id, "甲"),
            credential: credential(user_id),
            cookie: String::new(),
        };
        window.receive_login(reserved, result, tx);
    });
    runtime.frame(0.016);
}

/// 打开账号弹窗并等它出现
fn open_accounts(runtime: &mut Runtime<MainWindow>) {
    runtime.update(|window, _| window.open_accounts());
    runtime.settle_all();
    runtime.frame(0.016);
}

#[test]
fn accounts_open_from_the_rail() {
    let mut runtime = runtime();
    runtime.click("rail/account");
    assert_eq!(runtime.state.overlay, Some(Overlay::Accounts));
}

#[test]
fn clicking_another_account_makes_it_the_default() {
    let mut runtime = runtime();
    sign_in(&mut runtime, 1);
    sign_in(&mut runtime, 2);
    open_accounts(&mut runtime);
    runtime.click("accounts/1");
    assert!(runtime.state.accounts.is_default(AccountId(1)));
}

#[test]
fn logging_out_asks_for_confirmation_first() {
    let mut runtime = runtime();
    sign_in(&mut runtime, 1);
    open_accounts(&mut runtime);
    runtime.click("accounts/0/log-out");
    assert_eq!(
        (runtime.state.overlay, runtime.state.accounts.list().len()),
        (Some(Overlay::ConfirmLogOut(AccountId(0))), 1)
    );
}

/// 确认后删除账号, 回到账号弹窗
#[test]
fn confirming_log_out_removes_the_account() {
    let mut runtime = runtime();
    sign_in(&mut runtime, 1);
    open_accounts(&mut runtime);
    runtime.click("accounts/0/log-out");
    runtime.settle_all();
    runtime.frame(0.016);
    runtime.click("log-out/confirm");
    assert_eq!(
        (runtime.state.overlay, runtime.state.accounts.list().len()),
        (Some(Overlay::Accounts), 0)
    );
}
