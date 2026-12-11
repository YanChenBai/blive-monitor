mod accounts;
mod caption;
mod composer;
mod controls;
mod divider;
mod emoticons;
mod flyout;
mod layouts;
mod menus;
mod mixer;
mod pane;
mod popout;
mod rearrange;
mod rooms;
mod search;
mod senders;
mod session;
mod volume_hint;

use std::time::{Duration, Instant};

use blm_api::{LiveEvent, Room};
use blm_layout::{Layout, LayoutError, PaneId, Preset};
use blm_ui::{Glass, Origin, avatar, glass, theme};
use rune::{
    App, AppSpec, Color, Cx, DragPayload, El, Key, KeyEvent, Titlebar, Transition, Tx, Waker,
    WindowHandle, el, row, text,
};

pub(crate) use self::accounts::LoginResult;
use self::composer::Composer;
use self::controls::AutoHide;
use self::flyout::Flyout;
use self::popout::{Docking, Popout};
use self::rearrange::Gesture;
use self::rooms::{Page, Reflow};
use self::search::{Purpose, Search};
use self::volume_hint::VolumeHint;
use crate::accounts::{AccountId, Accounts};
use crate::background::{Message, Services, Task};
use crate::library::Library;
use crate::live::{DanmakuLayer, Live, LiveId, LiveMessage, MasterVolume};
use crate::panes::Panes;
use crate::pictures::{Pictures, Shape};
use crate::saved::{self, Loaded, Saved, SavedLayout, SavedWindow, Saver};

/// 第一次打开时的窗口大小
const INITIAL_SIZE: (f32, f32) = (1280.0, 720.0);

/// 窗口最小的大小: 标题栏的按钮放得下一行, 窄窗格的输入框和各个弹层也放得下
const MIN_SIZE: (f32, f32) = (480.0, 360.0);

/// 窗口顶部这么高的区域相当于标题栏
const TITLEBAR_HEIGHT: f32 = 32.0;

/// 相邻窗格之间的缝
const PANE_GAP: f32 = 1.0;

/// 提示显示多久
const NOTICE_DURATION: Duration = Duration::from_secs(4);

/// 打开主窗口, 直到它关闭才返回
pub(crate) fn run() {
    let (saved, credentials, saver) = match saved::load() {
        Ok(Loaded {
            saved,
            credentials,
            saver,
        }) => (saved, credentials, Some(saver)),
        Err(error) => {
            tracing::error!("读取数据失败：{error:#}");
            (Saved::default(), Vec::new(), None)
        }
    };
    let placement = saved.session.window.map(SavedWindow::placement);
    let mut restored = Some((saved.session.clone(), saver));

    let spec = AppSpec {
        setup: Some(MainWindow::set_up),
        poll: Some(MainWindow::poll),
        on_key: Some(MainWindow::handle_key),
        min_size: Some(MIN_SIZE),
        ..AppSpec::new("Blive Monitor", INITIAL_SIZE, MainWindow::new, view)
    };

    let app = App::new(spec)
        .init(move || MainWindow::from_saved(saved, credentials))
        .titlebar(Titlebar::new(TITLEBAR_HEIGHT).controls(false))
        .on_placement(MainWindow::move_window)
        .on_close(MainWindow::save_now)
        .on_quit(MainWindow::save_now);
    let app = match placement {
        Some(placement) => app.window_placement(placement),
        None => app,
    };

    // 播放器要等窗口显示后才能创建
    let state = app.handle();
    app.on_ready(move |handle| {
        if let Some((session, saver)) = restored.take() {
            let handle = handle.clone();
            state.update(move |window, tx| window.restore(handle, session, saver, tx));
        }
    })
    .run();
}

/// 主窗口的全部状态
struct MainWindow {
    /// 启动后台线程失败时为空, 这时只能显示原因
    services: Option<Services>,

    /// 主播头像, 窗口打开后才有
    pictures: Option<Pictures>,

    /// 布局和正在播放的直播
    panes: Panes<Live>,

    /// 按比例影响所有直播的音量
    master: MasterVolume,

    /// 换到更小的布局时放不下的直播, 换回来时恢复
    parked: Vec<u64>,

    /// 自己保存的布局, 按保存的先后排列
    saved_layouts: Vec<SavedLayout>,

    /// 打开着的独立窗口
    popouts: Vec<Popout>,

    /// 添加过的直播间
    library: Library,

    /// 登录过的账号
    accounts: Accounts,

    /// 正在进行的登录, 一次只能有一个
    login: Option<Task>,

    /// 启动后检查账号登录的任务
    account_check: Option<Task>,

    /// 正在查询的开播状态, 重新查询时取消上一次
    rooms_request: Option<Task>,

    /// 上次查到开播状态的时间, 还没查到过时为空
    rooms_checked_at: Option<Instant>,

    /// 下一次播放的标识
    next_live: u64,

    /// 窗口的大小, 单位是逻辑像素
    size: (f32, f32),

    /// 当前打开的弹层
    overlay: Option<Overlay>,

    /// 模态框从哪里弹出, 点按钮打开时是按下的位置
    modal_origin: Origin,

    /// 搜索框的状态
    search: Search,

    /// 控制条上方的小面板
    flyout: Flyout,

    /// 发弹幕的输入框
    composer: Composer,

    /// 鼠标不动时隐藏控件
    auto_hide: AutoHide,

    /// 正在进行的拖动
    gesture: Option<Gesture>,

    /// 鼠标靠近窗口顶部, 显示窗口按钮
    is_near_top: bool,

    /// 正在看的页面
    page: Page,

    /// 直播间页每行几张卡片
    reflow: Reflow,

    /// 鼠标所在的直播, 在窗格或者独立窗口里
    hovered: Option<LiveId>,

    /// 下一次刷新开播时长的时间
    next_tick: f64,

    /// 正在显示的提示
    notice: Option<Notice>,

    /// 滚轮调音量时画面中间的提示
    volume_hint: Option<VolumeHint>,

    /// [`MainWindow::now`] 的起点
    epoch: Instant,

    /// 窗口显示之后才有
    handle: Option<WindowHandle>,

    /// 最近一次的窗口位置, 最小化时不更新
    placement: Option<SavedWindow>,

    /// 窗口是否置顶
    is_on_top: bool,

    /// 恢复完成之前为空, 避免把还没打开的直播存成空窗格
    saver: Option<Saver>,

    /// 下一次检查是否需要保存的时间
    next_save: f64,
}

/// 盖在窗格上面, 一次只能有一个的界面
#[derive(Clone, Copy, Debug, PartialEq)]
enum Overlay {
    /// 搜索框
    Search,

    /// 调音台
    Mixer,

    /// 账号弹窗
    Accounts,

    /// 退出账号前的确认
    ConfirmLogOut(AccountId),

    /// 窗格的右键菜单
    PaneMenu {
        /// 点击的窗格
        pane: PaneId,

        /// 鼠标的横向位置
        x: f32,

        /// 鼠标的纵向位置
        y: f32,
    },

    /// 窄窗格里发弹幕的弹层
    Composer {
        /// 发弹幕按钮所在的直播
        live_id: LiveId,

        /// 发给哪个直播间, 真实房间号
        room_id: u64,
    },

    /// 切换发弹幕账号的弹层
    Senders {
        /// 头像所在的直播
        live_id: LiveId,

        /// 给哪个直播间选, 真实房间号
        room_id: u64,

        /// 从窄窗格的输入弹层打开, 这时挂在发弹幕按钮上
        is_from_popover: bool,
    },

    /// 选表情的弹层
    Emoticons {
        /// 表情按钮所在的直播
        live_id: LiveId,

        /// 发给哪个直播间, 真实房间号
        room_id: u64,

        /// 从窄窗格的输入弹层打开, 这时挂在发弹幕按钮上
        is_from_popover: bool,
    },

    /// 窗口窄时收起的顶部按钮列成的菜单, 挂在对应的省略号下面
    CaptionMenu(caption::more::Menu),

    /// 选择窗格布局的弹层, 不遮住窗格, 选了能直接看到变化
    Layouts {
        /// 从右键菜单打开时跟着菜单的位置, 为空时挂在顶部的布局按钮下面
        at: Option<(f32, f32)>,
    },
}

/// 短暂显示的提示
struct Notice {
    /// 提示的内容
    text: String,

    /// 到这个时间隐藏, [`MainWindow::now`] 的秒数
    hides_at: f64,
}

impl MainWindow {
    /// 没有直播的四格窗口
    fn new() -> Self {
        Self {
            services: None,
            pictures: None,
            panes: Panes::new(Preset::Four),
            master: MasterVolume::default(),
            parked: Vec::new(),
            saved_layouts: Vec::new(),
            popouts: Vec::new(),
            library: Library::default(),
            accounts: Accounts::default(),
            login: None,
            account_check: None,
            rooms_request: None,
            rooms_checked_at: None,
            next_live: 0,
            size: INITIAL_SIZE,
            overlay: None,
            modal_origin: Origin::CENTER,
            search: Search::default(),
            flyout: Flyout::default(),
            composer: Composer::default(),
            auto_hide: AutoHide::default(),
            gesture: None,
            is_near_top: false,
            page: Page::Panes,
            reflow: Reflow::default(),
            hovered: None,
            next_tick: 0.0,
            notice: None,
            volume_hint: None,
            epoch: Instant::now(),
            handle: None,
            placement: None,
            is_on_top: false,
            saver: None,
            next_save: 0.0,
        }
    }

    /// 启动后台服务, 失败时在窗口里说明
    fn set_up(&mut self, waker: Waker) {
        self.pictures = Some(Pictures::new(waker.clone()));

        match Services::new(waker, self.accounts.default_credential()) {
            Ok(services) => {
                if let Some(pictures) = &mut self.pictures {
                    pictures.prune(&services);
                }
                self.services = Some(services);
            }
            Err(error) => {
                tracing::error!("启动失败：{error:#}");
                self.notice = Some(Notice {
                    text: format!("启动失败：{error:#}"),
                    hides_at: f64::INFINITY,
                });
            }
        }
    }

    /// 处理后台消息, 播放器事件和定时, 有变化时返回 `true`
    fn poll(&mut self, seconds: f64, tx: &mut Tx) -> bool {
        let mut has_changed = self.receive_messages(tx);

        if let Some(pictures) = &mut self.pictures {
            has_changed |= pictures.poll();
        }

        if let Some(services) = &self.services {
            for live in lives_mut(&mut self.panes, &mut self.popouts) {
                has_changed |= live.poll_player(services);
            }
        }

        // 提示和自动隐藏可能由独立窗口里的操作开始计时, 用所有窗口共用的时钟比较
        let now = self.now();
        if self
            .notice
            .take_if(|notice| notice.hides_at <= now)
            .is_some()
        {
            has_changed = true;
        }
        has_changed |= self.poll_volume_hint(now);

        // 鼠标在画面上时每秒都会来这里, 顺便检查要不要隐藏控件
        let can_hide = self.overlay.is_none()
            && self.gesture.is_none()
            && !self.flyout.is_open()
            && !self.composer.is_focused();
        if self.hovered.is_some() && self.auto_hide.poll(now, can_hide) {
            // 不是由操作直接引起的改变默认没有动画
            tx.animated();
            has_changed = true;
        }

        // 鼠标在画面上且控件还没隐藏时保持每秒唤醒: 一方面刷新开播时长, 另一方面检查自动隐藏
        if self.hovered.is_some() && !self.auto_hide.is_hidden() && seconds >= self.next_tick {
            self.next_tick = seconds + 1.0;
            tx.wake_at(self.next_tick);
            if self
                .hovered
                .and_then(|id| self.live(id))
                .is_some_and(|live| live.started_at.is_some())
            {
                has_changed = true;
            }
        }

        if self.reflow.poll(seconds) {
            // 卡片要滑到新位置, 默认没有动画
            tx.animated();
            has_changed = true;
        }
        self.save_periodically(seconds, tx);

        has_changed
    }

    /// 处理所有后台消息, 有消息时返回 `true`
    fn receive_messages(&mut self, tx: &mut Tx) -> bool {
        let mut has_changed = false;

        while let Some(message) = self
            .services
            .as_ref()
            .and_then(|services| services.background.next_message())
        {
            match message {
                Message::Live(id, message) => has_changed |= self.receive_live(id, message),
                // 下载完成只送去后台解码, 画面尚未变化; 解码就绪后由 `pictures.poll` 触发重绘
                Message::Picture(url, result) => {
                    if let Some(pictures) = &mut self.pictures {
                        pictures.receive(url, result);
                    }
                }
                Message::Rooms(Ok(rooms)) => {
                    has_changed = true;
                    self.rooms_request = None;
                    self.rooms_checked_at = Some(Instant::now());
                    self.receive_rooms(rooms);
                }
                // 只影响列表里的开播标记, 播放时会再查询
                Message::Rooms(Err(error)) => {
                    self.rooms_request = None;
                    tracing::warn!("查询开播状态失败：{error}");
                }
                Message::Login(id, result) => {
                    has_changed = true;
                    self.receive_login(id, result, tx);
                }
                Message::AccountChecked(id, result) => {
                    has_changed = true;
                    self.receive_account_check(id, result);
                }
                Message::DanmakuLimit(room_id, result) => {
                    has_changed = true;
                    self.receive_limit(room_id, result);
                }
                Message::DanmakuSent(room_id, danmaku, result) => {
                    has_changed = true;
                    self.receive_sent(room_id, danmaku, result, tx);
                }
                Message::Emoticons(room_id, result) => {
                    has_changed = true;
                    self.receive_emoticons(room_id, result, tx);
                }
                Message::CachedEmoticons(room_id, packages) => {
                    has_changed = true;
                    self.receive_cached_emoticons(room_id, packages);
                }
            }
        }

        has_changed
    }

    /// 把消息交给对应的直播, 并记住直播间信息, 界面有可见变化时返回 `true`
    fn receive_live(&mut self, id: LiveId, message: LiveMessage) -> bool {
        // 已经移出的直播可能还有消息在路上
        let Some(room_id) = self.live(id).map(|live| live.room_id) else {
            return false;
        };
        // 开播, 下播和改标题记到列表上, 直播间页和搜索不用等下次查询
        if let LiveMessage::Event(event) = &message {
            self.library.apply_event(room_id, event);
        }

        // 图片在后台下载, 收到消息时就开始, 显示时多半已经好了
        match &message {
            LiveMessage::Room(room) => {
                self.request_picture(&room.avatar_url);
                self.library.insert(room.clone());
            }
            LiveMessage::Event(LiveEvent::Danmaku(danmaku)) => {
                for url in DanmakuLayer::image_urls(danmaku) {
                    self.request_image(url);
                }
            }
            LiveMessage::Event(LiveEvent::Gift(gift)) => {
                if let Some(url) = &gift.image_url {
                    self.request_image(url);
                }
            }
            _ => {}
        }

        let live = lives_mut(&mut self.panes, &mut self.popouts).find(|live| live.id == id);
        match (live, &self.services) {
            (Some(live), Some(services)) => live.receive(message, services),
            _ => false,
        }
    }

    /// 更新添加过的直播间, 并下载新的头像
    fn receive_rooms(&mut self, rooms: Vec<Room>) {
        if let (Some(pictures), Some(services)) = (&mut self.pictures, &self.services) {
            for room in &rooms {
                pictures.request(&room.avatar_url, Shape::Square, services);
            }
        }
        self.library.update(rooms);

        // 开播后封面可能换了
        if self.page == Page::Rooms {
            self.request_covers();
        }
    }

    /// 主播头像, 还没有下载好时显示名字的第一个字
    fn avatar(&self, room: &Room, size: f32) -> El {
        self.picture(&room.name, &room.avatar_url, size)
    }

    /// 圆形头像, 还没有下载好时显示名字的第一个字
    fn picture(&self, name: &str, url: &str, size: f32) -> El {
        let pixels = self
            .pictures
            .as_ref()
            .and_then(|pictures| pictures.get(url));

        avatar(name, pixels, size)
    }

    /// 下载头像, 已经有了时什么也不做
    fn request_picture(&mut self, url: &str) {
        self.request_shaped(url, Shape::Square);
    }

    /// 下载表情或礼物图片, 保持原来的比例
    fn request_image(&mut self, url: &str) {
        self.request_shaped(url, Shape::KeepRatio);
    }

    /// 按指定的方式下载图片, 已经有了时什么也不做
    fn request_shaped(&mut self, url: &str, shape: Shape) {
        if let (Some(pictures), Some(services)) = (&mut self.pictures, &self.services) {
            pictures.request(url, shape, services);
        }
    }

    /// 窗口的快捷键, 已经处理时返回 `true`
    fn handle_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            // 鼠标在哪个窗格上就给哪个直播间发
            Key::Enter if self.overlay.is_none() && self.page == Page::Panes => {
                let Some(live_id) = self.hovered else {
                    return false;
                };
                self.focus_composer(live_id, tx);
                true
            }
            Key::Command('k') => {
                self.open_search(Purpose::Add(None));
                true
            }
            Key::Escape if self.overlay.is_none() && self.page == Page::Rooms => {
                self.show_page(Page::Panes);
                true
            }
            Key::Escape if self.panes.solo().is_some() => {
                self.panes.leave_solo();
                true
            }
            _ => false,
        }
    }

    /// 窗格页的宽高, 窗格页占满整个窗口
    fn page_size(&self) -> (f32, f32) {
        self.size
    }

    /// 把窗口里的位置换成占窗格页宽高的比例
    fn page_point(&self, [x, y]: [f32; 2]) -> (f32, f32) {
        let (width, height) = self.page_size();

        (x / width, y / height)
    }

    /// 打开搜索框, 并更新开播状态
    fn open_search(&mut self, purpose: Purpose) {
        self.search = Search::new(purpose);
        self.flyout.close();
        self.overlay = Some(Overlay::Search);
        self.modal_origin = Origin::CENTER;
        self.refresh_stale_rooms();
    }

    /// 关闭当前的弹层
    fn close_overlay(&mut self) {
        self.overlay = None;
    }

    /// 打开模态框, 让它从按下的位置弹出
    fn open_at_press(&mut self, tx: &mut Tx, open: impl FnOnce(&mut Self)) {
        open(self);

        if let Some(point) = tx.press_point() {
            self.modal_origin = Origin::at([point.window_x, point.window_y], self.size);
        }
    }

    /// 显示提示, 一段时间后自动隐藏
    fn show_notice(&mut self, text: impl Into<String>, tx: &mut Tx) {
        let hides_at = self.now() + NOTICE_DURATION.as_secs_f64();
        tx.wake_after(NOTICE_DURATION);
        self.notice = Some(Notice {
            text: text.into(),
            hides_at,
        });
    }

    /// 所有窗口共用的时钟, 秒
    ///
    /// Rune 的 `tx.clock()` 每个窗口各从自己打开时算起; 独立窗口里记下的时间拿到主窗口的
    /// `poll` 里比较会差出两个窗口打开的间隔, 提示会一出现就消失, 所以跨窗口的计时都用它
    fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    /// 播放直播间
    ///
    /// 已经在播放时不重复打开, 只提示
    fn play(&mut self, room_id: u64, purpose: Purpose, tx: &mut Tx) {
        let room_id = self.library.find(room_id).map_or(room_id, |room| room.id);
        if self.lives().any(|live| live.is_room(room_id)) {
            self.panes.leave_solo();
            self.show_notice("这个直播间已经在播放", tx);
            return;
        }

        let pane = match purpose {
            Purpose::Replace(pane) => Ok(pane),
            Purpose::Add(preferred) => self.panes.vacancy(preferred, self.page_size()),
        };
        match pane {
            Ok(pane) => self.start(pane, room_id),
            Err(LayoutError::Full) => self.show_notice("窗格已满，请先移出一个", tx),
            Err(error) => {
                tracing::error!("放入窗格失败：{error}");
                self.show_notice("没有可用的窗格", tx);
            }
        }
    }

    /// 在窗格里播放, 使用这个直播间上次的设置
    fn start(&mut self, pane: PaneId, room_id: u64) {
        self.remember_settings();
        self.parked.retain(|parked| *parked != room_id);

        let settings = self.library.settings(room_id);
        let Some(services) = &self.services else {
            return;
        };

        let id = LiveId(self.next_live);
        self.next_live += 1;
        let mut live = Live::start(id, room_id, settings, services);
        live.set_master(self.master);
        self.panes.put(pane, live);
    }

    /// 换布局
    ///
    /// 放不下的直播停止播放但会记住, 有空窗格时恢复
    fn apply_layout(&mut self, layout: Layout) {
        self.remember_settings();
        let excess = self.panes.apply(layout);
        let excess = excess.iter().map(|live| live.room_id);
        self.parked.splice(0..0, excess);

        let vacancies: Vec<_> = self
            .panes
            .layout()
            .panes()
            .iter()
            .map(blm_layout::Pane::id)
            .filter(|pane| self.panes.get(*pane).is_none())
            .collect();
        let restored = self.parked.len().min(vacancies.len());
        let parked: Vec<_> = self.parked.drain(..restored).collect();
        for (pane, room_id) in vacancies.into_iter().zip(parked) {
            self.start(pane, room_id);
        }
    }

    /// 对窗格里的直播执行操作, 空窗格忽略
    fn with_live(&mut self, id: LiveId, action: impl FnOnce(&mut Live, &Services)) {
        let live = lives_mut(&mut self.panes, &mut self.popouts).find(|live| live.id == id);
        if let (Some(live), Some(services)) = (live, &self.services) {
            action(live, services);
        }
    }

    /// 按标识找直播, 窗格和独立窗口里的都算
    fn live(&self, id: LiveId) -> Option<&Live> {
        self.lives().find(|live| live.id == id)
    }

    /// 所有正在播放的直播, 窗格和独立窗口里的都算
    fn lives(&self) -> impl Iterator<Item = &Live> {
        let in_panes = self.panes.contents().map(|(_, live)| live);

        in_panes.chain(self.popouts.iter().map(|popout| &popout.live))
    }
}

/// 所有正在播放的直播, 可以修改
///
/// 只借用这两个字段, 调用的地方还能同时读别的字段
fn lives_mut<'a>(
    panes: &'a mut Panes<Live>,
    popouts: &'a mut [Popout],
) -> impl Iterator<Item = &'a mut Live> {
    let in_popouts = popouts.iter_mut().map(|popout| &mut popout.live);

    panes.contents_mut().chain(in_popouts)
}

/// 生成整个窗口, 后面的盖在前面的上面
fn view(window: &MainWindow, cx: &mut Cx<MainWindow>) -> El {
    cx.help_look(theme::help_look());

    let size = cx.window_size();
    let caption_span = window.is_near_top.then(|| caption::span(window));
    let panes = window
        .panes
        .layout()
        .panes()
        .iter()
        .filter_map(|pane| pane::view(window, pane.id(), size, caption_span));

    // 独立窗口的画面可以拖回这里的窗格; 放下目标不接普通的点击, 不影响窗格的操作
    let page = controls::reveal_on_move(el().key("page").w_full().h_full())
        .accepts_payload(|_: &MainWindow, payload: &DragPayload| payload.is::<Docking>())
        .on_payload_hover(rearrange::dock_hover)
        .on_payload_drop(rearrange::dock_drop)
        .children(panes)
        .children(divider::view(window, size))
        .children(rearrange::view(window, size))
        .children(rearrange::dragged_view(window, size));

    el().key("window")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .on_layout(|window: &mut MainWindow, [_, _, width, height]| {
            window.size = (width, height);
        })
        .child(page)
        .children(rooms::view(window))
        .child(caption::view(window, cx.is_maximized()))
        .children(flyout::view(window, None))
        .children(overlay_view(window, None))
        .children(window.notice.as_ref().map(notice_view))
}

/// 生成当前打开的弹层
///
/// `popout` 是要生成的独立窗口里的直播, 主窗口为空; 窗格的弹层只出现在窗格所在的窗口
fn overlay_view(window: &MainWindow, popout: Option<LiveId>) -> Vec<El> {
    let live_id = match window.overlay {
        Some(
            Overlay::Composer { live_id, .. }
            | Overlay::Senders { live_id, .. }
            | Overlay::Emoticons { live_id, .. },
        ) => Some(live_id),
        _ => None,
    };
    let owner = live_id.filter(|live_id| window.is_popped(*live_id));
    if owner != popout {
        return Vec::new();
    }

    match window.overlay {
        None => Vec::new(),
        Some(Overlay::Search) => search::view(window).into(),
        Some(Overlay::Mixer) => mixer::view(window).into(),
        Some(Overlay::Accounts) => accounts::view(window).into(),
        Some(Overlay::ConfirmLogOut(id)) => accounts::confirm_view(window, id)
            .into_iter()
            .flatten()
            .collect(),
        Some(Overlay::PaneMenu { pane, x, y }) => menus::pane_menu(window, pane, x, y),
        Some(Overlay::Composer { live_id, room_id }) => {
            vec![composer::popover_view(window, live_id, room_id)]
        }
        Some(Overlay::Emoticons {
            live_id,
            room_id,
            is_from_popover,
        }) => vec![emoticons::view(window, live_id, room_id, is_from_popover)],
        Some(Overlay::Senders {
            live_id,
            room_id,
            is_from_popover,
        }) => vec![senders::view(window, live_id, room_id, is_from_popover)],
        Some(Overlay::Layouts { at }) => layouts::layouts(window, at),
        Some(Overlay::CaptionMenu(menu)) => vec![caption::more::menu(window, menu)],
    }
}

/// 窗口底部的提示
fn notice_view(notice: &Notice) -> El {
    let label = row().px(18.0).py(10.0).radius(theme::RADIUS_POPOVER).child(
        text(notice.text.as_str())
            .font(theme::TEXT)
            .color(theme::FOREGROUND),
    );
    let label = glass(label, Glass::Regular);

    row()
        .key("notice")
        .pin(Some(0.0), None, Some(0.0), Some(48.0))
        .justify_center()
        .transition(Transition::opacity())
        .transition_motion(theme::ENTER, theme::EXIT)
        .child(label)
}

#[cfg(test)]
mod tests;
