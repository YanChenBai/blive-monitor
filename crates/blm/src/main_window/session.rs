use std::time::Duration;

use rune::{Tx, WindowHandle, WindowPlacement};

use blm_api::Credential;

use super::{MainWindow, Notice};
use crate::accounts::{AccountId, Accounts};
use crate::background::Message;
use crate::library::Library;
use crate::panes::Panes;
use crate::saved::{Saved, SavedWindow, Saver, Session};

/// 隔这么多秒检查一次有没有变化
const SAVE_INTERVAL: f64 = 2.0;

/// 开播状态查到后这么久以内算新的, 打开搜索框或直播间页时不再查询
///
/// 正在播放的直播间由直播连接随时更新, 不受影响; 手动刷新也不受影响
const ROOMS_FRESH_FOR: Duration = Duration::from_secs(60);

impl MainWindow {
    /// 按保存的数据创建
    ///
    /// 直播要等窗口显示后由 [`Self::restore`] 打开
    pub(super) fn from_saved(saved: Saved, credentials: Vec<(AccountId, Credential)>) -> Self {
        let mut window = Self::new();
        window.library = Library::new(saved.rooms);
        window.accounts = Accounts::new(saved.accounts, credentials);
        window.placement = saved.session.window;
        window.is_on_top = saved.session.is_on_top;
        window.master = saved.session.master.normalized();
        window.saved_layouts = saved.session.layouts;
        if let Some(layout) = saved.session.layout {
            window.panes = Panes::from_layout(layout);
        }

        window
    }

    /// 打开上次的直播, 之后开始保存
    ///
    /// `saver` 为空表示读取失败, 为了不覆盖原来的数据, 这次不保存
    pub(super) fn restore(
        &mut self,
        handle: WindowHandle,
        session: Session,
        saver: Option<Saver>,
        tx: &mut Tx,
    ) {
        handle.set_always_on_top(self.is_on_top);
        self.handle = Some(handle);

        // 后台没有启动时直播都打不开, 这时保存会把窗格清空
        if self.services.is_none() {
            return;
        }

        self.parked = session.parked;
        for (pane, room_id) in session.panes {
            if self.panes.layout().rect(pane).is_some() {
                self.start(pane, room_id);
            }
        }
        self.refresh_rooms();
        self.check_accounts();
        let urls: Vec<_> = self
            .accounts
            .list()
            .iter()
            .map(|account| account.avatar_url.clone())
            .collect();
        for url in &urls {
            self.request_picture(url);
        }

        if saver.is_none() {
            self.notice = Some(Notice {
                text: "读取数据失败，这次的改动不会保存".to_owned(),
                hides_at: f64::INFINITY,
            });
        }
        self.saver = saver;
        tx.request_poll();
    }

    /// 开播状态不是刚查过时重新查询
    pub(super) fn refresh_stale_rooms(&mut self) {
        let is_fresh = self
            .rooms_checked_at
            .is_some_and(|checked_at| checked_at.elapsed() < ROOMS_FRESH_FOR);
        if is_fresh {
            return;
        }

        self.refresh_rooms();
    }

    /// 查询添加过的直播间有没有开播, 正在查询时不重复请求
    pub(super) fn refresh_rooms(&mut self) {
        let Some(services) = &self.services else {
            return;
        };
        if self.rooms_request.is_some() {
            return;
        }

        let user_ids: Vec<_> = self
            .library
            .rooms()
            .iter()
            .map(|saved| saved.room.user_id)
            .collect();
        if user_ids.is_empty() {
            return;
        }

        let client = services.client.clone();
        let outbox = services.background.outbox();
        self.rooms_request = Some(services.background.spawn(async move {
            let result = client.live_statuses(&user_ids).await;
            outbox.send(Message::Rooms(result));
        }));
    }

    /// 置顶窗口, 或者取消置顶
    pub(super) fn toggle_on_top(&mut self) {
        self.is_on_top = !self.is_on_top;
        if let Some(handle) = &self.handle {
            handle.set_always_on_top(self.is_on_top);
        }
    }

    /// 记下窗口的位置
    ///
    /// 不影响界面, 所以总是返回 `false`
    pub(super) fn move_window(&mut self, placement: WindowPlacement, _tx: &mut Tx) -> bool {
        if let Some(placement) = SavedWindow::new(&placement) {
            self.placement = Some(placement);
        }

        false
    }

    /// 把正在播放的直播的设置记到直播间上
    ///
    /// 关闭直播之前也要调用
    pub(super) fn remember_settings(&mut self) {
        let lives = self.panes.contents().map(|(_, live)| live);
        let lives = lives.chain(self.popouts.iter().map(|popout| &popout.live));
        for live in lives {
            self.library.remember(live.room_id, live.settings());
        }
    }

    /// 到时间时保存, 并安排下一次
    pub(super) fn save_periodically(&mut self, seconds: f64, tx: &mut Tx) {
        if self.saver.is_none() || seconds < self.next_save {
            return;
        }

        self.next_save = seconds + SAVE_INTERVAL;
        tx.wake_at(self.next_save);
        self.save();
    }

    /// 立即保存并等待写完, 用在窗口关闭和系统关机时
    pub(super) fn save_now(&mut self, _tx: &mut Tx) {
        self.save();
        if let Some(saver) = &self.saver {
            saver.flush();
        }
    }

    /// 交给后台线程保存, 没有变化时不写入
    fn save(&mut self) {
        self.remember_settings();

        let saved = self.snapshot();
        if let Some(saver) = &mut self.saver {
            saver.save(saved);
        }
    }

    /// 现在需要保存的全部数据
    pub(super) fn snapshot(&self) -> Saved {
        let mut panes: Vec<_> = self
            .panes
            .contents()
            .map(|(pane, live)| (pane, live.room_id))
            .collect();
        // 来自哈希表, 顺序不固定, 不排序会被当成有变化
        panes.sort_unstable_by_key(|(_, room_id)| *room_id);

        Saved {
            session: Session {
                window: self.placement,
                is_on_top: self.is_on_top,
                master: self.master,
                layout: Some(self.panes.layout().clone()),
                panes,
                parked: self.parked.clone(),
                layouts: self.saved_layouts.clone(),
            },
            rooms: self.library.rooms().to_vec(),
            accounts: self.accounts.saved().clone(),
        }
    }
}
