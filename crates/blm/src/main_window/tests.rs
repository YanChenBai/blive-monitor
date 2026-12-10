use rune::{Env, Mods, Runtime, WheelEvent};

use super::*;
use crate::accounts::tests::{account, credential};
use crate::library::tests::room;
use crate::live::LiveSettings;
use crate::panes::Zone;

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

/// 打开搜索框时输入框自动获得焦点, 方向键直接切换结果
#[test]
fn down_arrow_selects_the_next_result() {
    let mut runtime = runtime();
    runtime.state.library.insert(room(1, "甲"));
    runtime.state.library.insert(room(2, "乙"));
    runtime.update(|window, _| window.open_search(Purpose::Add(None)));
    runtime.settle_all();
    runtime.frame(0.016);
    press(&mut runtime, Key::Down);
    assert_eq!(runtime.state.search.selected(), 1);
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

    (x * window.page_size().0, 200.0)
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

#[test]
fn layouts_open_under_the_top_button() {
    let mut runtime = runtime();
    runtime.click("caption/layout");
    assert_eq!(runtime.state.overlay, Some(Overlay::Layouts { at: None }));
}

/// 切开一个窗格, 布局不再是预设, 然后打开布局弹层
fn runtime_with_custom_layout() -> Runtime<MainWindow> {
    let mut runtime = runtime();
    runtime.update(|window, _| {
        let pane = window.panes.reading_order()[0];
        window.panes.split(pane, blm_layout::Side::Right).unwrap();
    });
    runtime.frame(0.016);
    runtime.click("caption/layout");

    runtime
}

#[test]
fn custom_layout_can_be_saved_from_the_popover() {
    let mut runtime = runtime_with_custom_layout();
    runtime.click("layouts/save");
    assert_eq!(runtime.state.saved_layouts.len(), 1);
}

#[test]
fn saved_layout_can_be_removed() {
    let mut runtime = runtime_with_custom_layout();
    runtime.click("layouts/save");
    runtime.frame(0.016);
    runtime.click("layouts/saved/0/remove");
    assert!(runtime.state.saved_layouts.is_empty());
}

#[test]
fn saved_layout_is_applied_on_click() {
    let mut runtime = runtime_with_custom_layout();
    runtime.click("layouts/save");
    runtime.click("layouts/4 格");
    runtime.frame(0.016);
    runtime.click("layouts/saved/0");
    assert_eq!(runtime.state.panes.layout().panes().len(), 5);
}

#[test]
fn search_opens_from_the_top_buttons() {
    let mut runtime = runtime();
    runtime.click("caption/search");
    assert_eq!(runtime.state.overlay, Some(Overlay::Search));
}

/// 点按钮打开的模态框从按下的位置弹出, 不是窗口中间
#[test]
fn modal_opened_by_click_grows_from_the_pointer() {
    let mut runtime = runtime();
    runtime.click("caption/mixer");
    assert_ne!(runtime.state.modal_origin, Origin::CENTER);
}

#[test]
fn mixer_opens_from_the_top_buttons() {
    let mut runtime = runtime();
    runtime.click("caption/mixer");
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
fn accounts_open_from_the_top_buttons() {
    let mut runtime = runtime();
    runtime.click("caption/account");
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

/// 有直播间信息的直播, 可以发弹幕
fn runtime_with_room() -> Runtime<MainWindow> {
    let mut runtime = runtime_with_live();
    let pane = first_pane(&runtime);
    runtime.update(|window, _| {
        if let Some(live) = window.panes.get_mut(pane) {
            live.room = Some(room(1, "甲"));
        }
    });
    runtime.frame(0.016);

    runtime
}

/// 第一个窗格里直播的标识
fn first_live(runtime: &Runtime<MainWindow>) -> LiveId {
    let pane = first_pane(runtime);
    runtime.state.panes.get(pane).unwrap().id
}

/// 第一个窗格里输入框的标识
fn composer_input(runtime: &Runtime<MainWindow>) -> String {
    composer::input_key(first_live(runtime))
}

/// 把焦点放到第一个窗格的输入框
fn focus_composer(runtime: &mut Runtime<MainWindow>) {
    let live_id = first_live(runtime);
    runtime.update(|window, tx| window.focus_composer(live_id, tx));
    runtime.frame(0.016);
}

#[test]
fn composer_asks_to_log_in_without_an_account() {
    let runtime = runtime_with_room();
    let login = format!("composer/{:?}/login", first_live(&runtime));
    assert!(runtime.find(&login).is_some());
}

#[test]
fn composer_stays_in_the_controls_without_clicking() {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    assert!(runtime.find(&composer_input(&runtime)).is_some());
}

/// Esc 离开输入框, 没发的文字还在
#[test]
fn escape_leaves_the_composer_and_keeps_the_draft() {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    focus_composer(&mut runtime);
    runtime.paste("你好");
    runtime.frame(0.016);

    press(&mut runtime, Key::Escape);
    assert_eq!(runtime.state.composer.draft(1), Some("你好"));
}

#[test]
fn escape_unfocuses_the_composer() {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    focus_composer(&mut runtime);

    press(&mut runtime, Key::Escape);
    assert!(!runtime.state.composer.is_focused());
}

#[test]
fn enter_over_a_pane_focuses_the_composer() {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    let live_id = first_live(&runtime);
    runtime.update(|window, _| window.hovered = Some(live_id));
    let enter = KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    };
    runtime.update_if(|window, tx| window.handle_key(&enter, tx));
    runtime.frame(0.016);
    assert!(runtime.state.composer.is_focused());
}

/// 第一个窗格里有直播, 布局换成 12 格, 窗格窄得放不下输入框
fn runtime_with_narrow_pane() -> Runtime<MainWindow> {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    runtime.update(|window, _| window.apply_layout(Layout::preset(Preset::Twelve)));
    runtime.frame(0.016);

    runtime
}

/// 窗格里唯一的直播
fn only_live(runtime: &Runtime<MainWindow>) -> LiveId {
    runtime.state.lives().next().unwrap().id
}

#[test]
fn narrow_pane_offers_a_compose_button() {
    let runtime = runtime_with_narrow_pane();
    let button = composer::compose_button_key(only_live(&runtime));
    assert!(runtime.find(&button).is_some());
}

#[test]
fn compose_button_opens_the_input_as_a_popover() {
    let mut runtime = runtime_with_narrow_pane();
    let live_id = only_live(&runtime);
    runtime.click(&composer::compose_button_key(live_id));
    assert!(matches!(
        runtime.state.overlay,
        Some(Overlay::Composer { live_id: opened, .. }) if opened == live_id
    ));
}

/// 登录了两个账号, 第一个窗格里有直播
fn runtime_with_two_accounts() -> Runtime<MainWindow> {
    let mut runtime = runtime_with_room();
    sign_in(&mut runtime, 1);
    sign_in(&mut runtime, 2);

    runtime
}

#[test]
fn sender_avatar_opens_the_account_popover() {
    let mut runtime = runtime_with_two_accounts();
    let live_id = first_live(&runtime);
    runtime.click(&format!("composer/{live_id:?}/sender"));
    assert!(matches!(
        runtime.state.overlay,
        Some(Overlay::Senders { live_id: opened, .. }) if opened == live_id
    ));
}

/// 选了不是默认的账号, 这个直播间记住它
#[test]
fn choosing_another_account_is_remembered_for_the_room() {
    let mut runtime = runtime_with_two_accounts();
    let pane = first_pane(&runtime);
    let other = runtime
        .state
        .accounts
        .list()
        .iter()
        .map(|account| account.id)
        .find(|id| !runtime.state.accounts.is_default(*id))
        .unwrap();

    let live_id = first_live(&runtime);
    runtime.click(&format!("composer/{live_id:?}/sender"));
    runtime.settle_all();
    runtime.click(&format!("senders/{}", other.0));
    assert_eq!(
        runtime.state.panes.get(pane).unwrap().settings().sender,
        Some(other)
    );
}

/// 打开直播间页的窗口
fn runtime_on_rooms() -> Runtime<MainWindow> {
    let mut runtime = runtime();
    runtime.state.library.insert(room(1, "甲"));
    runtime.state.show_page(Page::Rooms);
    runtime.frame(0.0);

    runtime
}

#[test]
fn room_page_lists_added_rooms() {
    let runtime = runtime_on_rooms();
    assert!(runtime.find("rooms/1").is_some());
}

#[test]
fn escape_leaves_the_room_page() {
    let mut runtime = runtime_on_rooms();
    let escape = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    runtime.update_if(|window, tx| window.handle_key(&escape, tx));
    assert_eq!(runtime.state.page, Page::Panes);
}

/// 直播间页盖住窗格, 点空白处不会打开窗格的搜索
#[test]
fn clicks_on_the_room_page_do_not_reach_the_panes() {
    let mut runtime = runtime_on_rooms();
    runtime.pointer_down(100.0, 600.0);
    runtime.pointer_up(100.0, 600.0);
    runtime.frame(0.0);
    assert_eq!(runtime.state.overlay, None);
}

#[test]
fn removed_room_leaves_the_room_page() {
    let mut runtime = runtime_on_rooms();
    runtime.update(|window, tx| window.remove_room(1, tx));
    runtime.frame(0.0);
    assert!(runtime.find("rooms/1").is_none());
}

/// 删除按钮在卡片里面, 点它只删除, 不会同时在窗格里播放
#[test]
fn removing_from_a_card_does_not_play_it() {
    let mut runtime = runtime_on_rooms();
    runtime.click("rooms/1/remove");
    runtime.frame(0.0);
    assert!(runtime.state.library.find(1).is_none() && runtime.state.page == Page::Rooms);
}

/// 第一个窗格里的直播放到了独立窗口里, 返回直播的标识
fn runtime_with_popout() -> (Runtime<MainWindow>, LiveId) {
    let mut runtime = runtime_with_room();
    let live_id = first_live(&runtime);
    let pane = first_pane(&runtime);
    runtime.update(|window, tx| window.pop_out(pane, tx));
    runtime.frame(0.016);

    (runtime, live_id)
}

#[test]
fn popping_out_frees_the_pane() {
    let (runtime, _) = runtime_with_popout();
    assert!(runtime.state.panes.is_empty());
}

#[test]
fn popped_live_keeps_playing() {
    let (runtime, live_id) = runtime_with_popout();
    assert!(runtime.state.is_popped(live_id));
}

#[test]
fn bringing_back_puts_the_live_into_an_empty_pane() {
    let (mut runtime, live_id) = runtime_with_popout();
    runtime.update(|window, _| window.bring_back(live_id));
    assert!(
        runtime
            .state
            .panes
            .find(|live| live.id == live_id)
            .is_some()
    );
}

#[test]
fn bringing_back_closes_the_popout() {
    let (mut runtime, live_id) = runtime_with_popout();
    runtime.update(|window, _| window.bring_back(live_id));
    assert!(runtime.state.popouts.is_empty());
}

/// 弹层打开会拿走悬停, 鼠标原本在画面上时控件的静止不透明度已经是 1, 不会闪
#[test]
fn controls_rest_visible_while_the_pointer_is_over_the_live() {
    let mut runtime = runtime_with_room();
    let live_id = first_live(&runtime);
    runtime.update(|window, _| window.hovered = Some(live_id));
    assert!((controls::rest_opacity(&runtime.state, live_id) - 1.0).abs() < f32::EPSILON);
}

#[test]
fn controls_rest_hidden_when_the_pointer_is_elsewhere() {
    let runtime = runtime_with_room();
    let live_id = first_live(&runtime);
    assert!(controls::rest_opacity(&runtime.state, live_id).abs() < f32::EPSILON);
}

/// 窄到放不下全部顶部按钮的窗口, 停在 `page`
fn narrow_runtime_on(page: Page, width: f32) -> Runtime<MainWindow> {
    let size = (width, MIN_SIZE.1);

    // 测试里的 Runtime 不回调 on_layout, 窗口大小直接给
    let mut window = MainWindow::new();
    window.size = size;
    window.page = page;
    let mut runtime = Runtime::new(window, view, size, Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime.frame(0.016);

    runtime
}

/// 窗格页在最小宽度 480 时正好放得下, 用更窄的宽度
fn narrow_runtime() -> Runtime<MainWindow> {
    narrow_runtime_on(Page::Panes, 400.0)
}

#[test]
fn narrow_window_collapses_buttons_into_the_menu() {
    let runtime = narrow_runtime();
    assert!(runtime.find("caption/more").is_some() && runtime.find("caption/pin").is_none());
}

#[test]
fn wide_window_has_no_more_button() {
    let runtime = runtime();
    assert!(runtime.find("caption/more").is_none());
}

#[test]
fn more_menu_lists_the_collapsed_buttons() {
    let mut runtime = narrow_runtime();
    runtime.click("caption/more");
    runtime.settle_all();
    assert!(runtime.find("caption/more/Pin").is_some());
}

#[test]
fn narrow_rooms_page_collapses_its_actions_in_their_own_capsule() {
    let runtime = narrow_runtime_on(Page::Rooms, MIN_SIZE.0);
    assert!(runtime.find("caption/actions/more").is_some() && runtime.find("rooms/add").is_none());
}

#[test]
fn actions_menu_lists_the_page_actions() {
    let mut runtime = narrow_runtime_on(Page::Rooms, MIN_SIZE.0);
    runtime.click("caption/actions/more");
    runtime.settle_all();
    assert!(runtime.find("caption/more/Add").is_some());
}

/// 在第一个窗格中间滚一格滚轮
fn wheel_on_first_live(runtime: &mut Runtime<MainWindow>, dy: f32) {
    let key = format!("live/{}", first_live(runtime).0);
    let (x, y) = runtime.find(&key).unwrap();
    runtime.wheel_event(WheelEvent::new(0.0, dy).at(x, y));
    runtime.frame(0.032);
}

#[test]
fn wheel_on_a_live_raises_its_volume() {
    let mut runtime = runtime_with_room();
    let before = runtime.state.live(first_live(&runtime)).unwrap().volume();

    wheel_on_first_live(&mut runtime, 120.0);

    let after = runtime.state.live(first_live(&runtime)).unwrap().volume();
    assert_eq!(after, before.saturating_add(5).min(100));
}

#[test]
fn wheel_on_a_live_shows_the_volume_hint() {
    let mut runtime = runtime_with_room();
    wheel_on_first_live(&mut runtime, -120.0);
    assert!(runtime.find("volume-hint").is_some());
}

#[test]
fn dragging_a_pane_out_of_the_window_pops_it_out() {
    let mut runtime = runtime_with_room();
    let live_id = first_live(&runtime);
    drag(&mut runtime, (300.0, 200.0), (-60.0, 200.0));
    assert!(runtime.state.is_popped(live_id));
}

#[test]
fn dragging_a_pane_inside_the_window_does_not_pop_it_out() {
    let mut runtime = runtime_with_room();
    drag(&mut runtime, (300.0, 200.0), (900.0, 200.0));
    assert!(runtime.state.popouts.is_empty());
}

#[test]
fn docking_into_an_empty_pane_moves_the_live_there() {
    let (mut runtime, live_id) = runtime_with_popout();
    let pane = first_pane(&runtime);
    runtime.update(|window, tx| window.dock(live_id, pane, Zone::Center, tx));
    assert_eq!(
        runtime.state.panes.get(pane).map(|live| live.id),
        Some(live_id)
    );
}

#[test]
fn docking_closes_the_popout() {
    let (mut runtime, live_id) = runtime_with_popout();
    let pane = first_pane(&runtime);
    runtime.update(|window, tx| window.dock(live_id, pane, Zone::Center, tx));
    assert!(runtime.state.popouts.is_empty());
}

/// 第一个窗格的直播在独立窗口里, 第二个窗格放着另一个直播
fn runtime_with_popout_and_second_live() -> (Runtime<MainWindow>, LiveId, PaneId) {
    let (mut runtime, live_id) = runtime_with_popout();
    let pane = runtime.state.panes.layout().panes()[1].id();
    runtime.update(|window, _| {
        let live = Live::new(LiveId(1), 2, LiveSettings::default(), Task::idle());
        window.panes.put(pane, live);
    });

    (runtime, live_id, pane)
}

#[test]
fn docking_on_a_playing_pane_swaps_the_two_lives() {
    let (mut runtime, live_id, pane) = runtime_with_popout_and_second_live();
    runtime.update(|window, tx| window.dock(live_id, pane, Zone::Center, tx));

    let in_pane = runtime.state.panes.get(pane).map(|live| live.id);
    assert!(in_pane == Some(live_id) && runtime.state.is_popped(LiveId(1)));
}

#[test]
fn docking_on_an_edge_splits_the_pane() {
    let (mut runtime, live_id, pane) = runtime_with_popout_and_second_live();
    let before = runtime.state.panes.layout().panes().len();
    runtime
        .update(|window, tx| window.dock(live_id, pane, Zone::Edge(blm_layout::Side::Right), tx));

    let after = runtime.state.panes.layout().panes().len();
    assert!(after == before + 1 && !runtime.state.is_popped(LiveId(1)));
}

/// 第二个窗格的直播放到了独立窗口里, 第一个窗格空着
fn runtime_with_second_pane_popped() -> (Runtime<MainWindow>, LiveId, PaneId) {
    let mut runtime = runtime();
    let pane = runtime.state.panes.layout().panes()[1].id();
    runtime.update(|window, tx| {
        let live = Live::new(LiveId(1), 2, LiveSettings::default(), Task::idle());
        window.panes.put(pane, live);
        window.pop_out(pane, tx);
    });

    (runtime, LiveId(1), pane)
}

#[test]
fn bringing_back_prefers_the_original_pane() {
    let (mut runtime, live_id, pane) = runtime_with_second_pane_popped();
    runtime.update(|window, _| window.bring_back(live_id));
    assert_eq!(
        runtime.state.panes.get(pane).map(|live| live.id),
        Some(live_id)
    );
}

#[test]
fn bringing_back_uses_another_pane_when_the_original_is_taken() {
    let (mut runtime, live_id, pane) = runtime_with_second_pane_popped();
    runtime.update(|window, _| {
        let live = Live::new(LiveId(2), 3, LiveSettings::default(), Task::idle());
        window.panes.put(pane, live);
        window.bring_back(live_id);
    });
    let first = first_pane(&runtime);
    assert_eq!(
        runtime.state.panes.get(first).map(|live| live.id),
        Some(live_id)
    );
}

/// 独立窗口比主窗口晚打开, 两个窗口的时钟差得很远; 主窗口的时钟不能让提示马上消失
#[test]
fn volume_hint_outlives_a_poll_with_a_much_later_window_clock() {
    let mut runtime = runtime_with_room();
    wheel_on_first_live(&mut runtime, 120.0);
    runtime.update(|window, tx| {
        window.poll(10_000.0, tx);
    });
    assert!(runtime.state.volume_hint.is_some());
}
