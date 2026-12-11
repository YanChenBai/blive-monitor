mod danmaku;
mod settings;
mod watch;

use std::time::Duration;

use blm_api::{ApiError, LiveEvent, Quality, QualityOption, REFERER, Room, Streams, USER_AGENT};
use blm_player::{EndReason, Player, PlayerError, PlayerEvent, PlayerOptions, Source};
use rune::NativeSurface;

use crate::accounts::AccountId;
use crate::background::{Services, Task};

pub(crate) use self::danmaku::DanmakuLayer;
use self::settings::MAX_VOLUME;
pub(crate) use self::settings::{
    DANMAKU_FONT_SIZE, DANMAKU_ROWS, DanmakuSettings, LiveSettings, MasterVolume,
};

/// 清晰度编号和它适合的窗格高度上限, 单位是物理像素
///
/// 更高的窗格用原画
const AUTOMATIC_QUALITIES: [(u32, Quality); 2] = [(400, Quality(150)), (800, Quality(250))];

/// 原画的编号, 主播推流的原始清晰度
const ORIGINAL_QUALITY: Quality = Quality(10_000);

/// 窗格大小稳定这么久才换清晰度, 拖动分隔线时不反复重连
const QUALITY_DELAY: Duration = Duration::from_secs(1);

/// 一次播放的标识, 后台消息用它找到对应的直播
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LiveId(pub(crate) u64);

/// 后台任务送回的结果
pub(crate) enum LiveMessage {
    /// 直播间的最新信息
    Room(Room),

    /// 获取直播间失败, 附带原因
    RoomFailed(String),

    /// 弹幕或直播间状态的变化
    Event(LiveEvent),

    /// 获取播放地址的结果
    Streams(Result<Streams, ApiError>),
}

/// 窗格上显示的播放状态
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Playback {
    /// 正在获取直播间或等待第一帧画面
    Loading,

    /// 正在播放
    Playing,

    /// 用户暂停了
    Paused,

    /// 主播没有开播, 开播后自动播放
    Offline,

    /// 出错了, 稍后自动重试
    ///
    /// 附带原因
    Reconnecting(String),

    /// 播放器本身用不了, 比如缺少 libmpv, 重试也没用, 等用户修好后点刷新
    ///
    /// 附带原因
    Unavailable(String),
}

/// 一个直播间的全部状态
///
/// 丢弃后播放和后台任务都会停止
pub(crate) struct Live {
    /// 区分同一个直播间的多次播放
    pub(crate) id: LiveId,

    /// 真实房间号, 获取到信息之前可能是短号
    pub(crate) room_id: u64,

    /// 直播间信息, 还没有获取到时为空
    pub(crate) room: Option<Room>,

    /// 当前的播放状态
    pub(crate) playback: Playback,

    /// 画面上的弹幕
    pub(crate) danmaku: DanmakuLayer,

    /// 发弹幕用的账号, 空表示用默认账号
    pub(crate) sender: Option<AccountId>,

    /// 开播时间, 从 1970 年起的秒数
    pub(crate) started_at: Option<u64>,

    /// 直播间提供的清晰度
    options: Vec<QualityOption>,

    /// 正在播放的清晰度
    current_quality: Option<Quality>,

    /// 用户选过的清晰度, 没选过时按窗格大小决定
    chosen_quality: Option<Quality>,

    /// 最近一次请求的清晰度, 用来判断是否需要重新请求
    requested_quality: Quality,

    /// 窗格的物理像素宽高, 还没有显示时是 0
    size: (u32, u32),

    /// 音量, 静音时也保留
    volume: u8,

    /// 是否静音
    is_muted: bool,

    /// 总音量, 只影响播放器, 不影响显示的音量
    master: MasterVolume,

    /// 播放器, 未开播时为空
    player: Option<Player>,

    /// 同一次取流得到的, 还没试过的备用地址
    backup_urls: Vec<String>,

    /// 连续失败的次数, 决定下次重试的间隔
    failures: u32,

    /// 接收直播间信息和弹幕的任务
    watch: Task,

    /// 正在获取播放地址的任务, 替换时取消上一次
    stream_request: Option<Task>,
}

impl Live {
    /// 开始跟踪直播间, 开播时自动播放
    ///
    /// `room_id` 可以是短号
    pub(crate) fn start(
        id: LiveId,
        room_id: u64,
        settings: LiveSettings,
        services: &Services,
    ) -> Self {
        Self::new(id, room_id, settings, spawn_watch(id, room_id, services))
    }

    /// 还没有获取到任何信息的直播, `watch` 是跟踪直播间的任务
    pub(crate) fn new(id: LiveId, room_id: u64, settings: LiveSettings, watch: Task) -> Self {
        Self {
            id,
            room_id,
            room: None,
            playback: Playback::Loading,
            danmaku: DanmakuLayer::new(settings.danmaku),
            sender: settings.sender,
            started_at: None,
            options: Vec::new(),
            current_quality: None,
            chosen_quality: settings.quality,
            requested_quality: settings.quality.unwrap_or(ORIGINAL_QUALITY),
            size: (0, 0),
            volume: settings.volume,
            is_muted: settings.is_muted,
            master: MasterVolume::default(),
            player: None,
            backup_urls: Vec::new(),
            failures: 0,
            watch,
            stream_request: None,
        }
    }

    /// 关闭后仍要记住的设置
    pub(crate) fn settings(&self) -> LiveSettings {
        LiveSettings {
            volume: self.volume,
            is_muted: self.is_muted,
            quality: self.chosen_quality,
            danmaku: self.danmaku.settings(),
            sender: self.sender,
        }
    }

    /// 判断是不是这个直播间, `id` 可以是短号
    pub(crate) fn is_room(&self, id: u64) -> bool {
        self.room_id == id
            || self
                .room
                .as_ref()
                .is_some_and(|room| room.short_id == Some(id))
    }

    /// 显示画面的地方, 还没有播放时为空
    pub(crate) fn surface(&self) -> Option<&NativeSurface> {
        self.player.as_ref().map(Player::surface)
    }

    /// 实际的音量, 静音时是 0
    pub(crate) fn volume(&self) -> u8 {
        if self.is_muted { 0 } else { self.volume }
    }

    /// 设置音量并取消静音
    pub(crate) fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(MAX_VOLUME);
        self.is_muted = false;
        self.apply_volume();
    }

    /// 设置总音量, 这个直播自己的音量不变
    pub(crate) fn set_master(&mut self, master: MasterVolume) {
        self.master = master;
        self.apply_volume();
    }

    /// 在当前音量上增减, 静音时从 0 开始
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "已经限制在 0..=100"
    )]
    pub(crate) fn change_volume(&mut self, delta: f32) {
        let volume = (f32::from(self.volume()) + delta).clamp(0.0, f32::from(MAX_VOLUME));
        self.set_volume(volume.round() as u8);
    }

    /// 静音, 或者恢复原来的音量
    pub(crate) fn toggle_muted(&mut self) {
        self.is_muted = !self.is_muted;
        self.apply_volume();
    }

    /// 直播间提供的清晰度, 还没有获取到时为空
    pub(crate) fn quality_options(&self) -> &[QualityOption] {
        &self.options
    }

    /// 实际播放的清晰度名字, 还没开始时为空
    pub(crate) fn quality_name(&self) -> &str {
        self.options
            .iter()
            .find(|option| Some(option.quality) == self.current_quality)
            .map_or("", |option| &option.name)
    }

    /// 用户选过的清晰度, 没有选过时为空
    pub(crate) fn chosen_quality(&self) -> Option<Quality> {
        self.chosen_quality
    }

    /// 选择清晰度, `None` 表示按窗格大小自动决定
    pub(crate) fn choose_quality(&mut self, quality: Option<Quality>, services: &Services) {
        self.chosen_quality = quality;

        if self.wanted_quality() != self.requested_quality {
            self.request_streams(Duration::ZERO, services);
        }
    }

    /// 窗格大小改变, 单位是物理像素
    ///
    /// 自动清晰度会跟着调整
    pub(crate) fn resize(&mut self, width: u32, height: u32, services: &Services) {
        self.size = (width, height);
        if let Some(player) = &self.player {
            player.set_size(width, height);
        }

        if self.wanted_quality() != self.requested_quality && self.is_active() {
            self.request_streams(QUALITY_DELAY, services);
        }
    }

    /// 暂停, 或者跳到最新画面继续播放
    pub(crate) fn toggle_paused(&mut self, services: &Services) {
        match self.playback {
            Playback::Paused => self.refresh(services),
            Playback::Playing | Playback::Loading | Playback::Reconnecting(_) => {
                self.stream_request = None;
                self.playback = Playback::Paused;
                if let Some(player) = &self.player {
                    player.set_paused(true);
                }
            }
            Playback::Offline | Playback::Unavailable(_) => {}
        }
    }

    /// 换账号后重新连接弹幕, 正在播放时重新获取地址
    ///
    /// 登录后能拿到更高的清晰度, 弹幕也能看到完整的用户名
    pub(crate) fn switch_account(&mut self, services: &Services) {
        self.watch = spawn_watch(self.id, self.room_id, services);

        if self.is_active() {
            self.refresh(services);
        }
    }

    /// 重新获取地址, 从最新画面开始播放
    pub(crate) fn refresh(&mut self, services: &Services) {
        self.failures = 0;
        self.playback = Playback::Loading;
        self.request_streams(Duration::ZERO, services);
    }

    /// 处理后台任务的结果, 界面状态有变化时返回 `true`
    pub(crate) fn receive(&mut self, message: LiveMessage, services: &Services) -> bool {
        match message {
            LiveMessage::Room(room) => {
                self.update_room(room, services);
                true
            }
            LiveMessage::RoomFailed(reason) => {
                if self.room.is_none() {
                    self.playback = Playback::Reconnecting(reason);
                    true
                } else {
                    false
                }
            }
            LiveMessage::Event(event) => self.handle_event(event, services),
            LiveMessage::Streams(Ok(streams)) => {
                self.play(streams, services);
                true
            }
            LiveMessage::Streams(Err(error)) => {
                self.reconnect(error.to_string(), services);
                true
            }
        }
    }

    /// 处理播放器事件, 有变化时返回 `true`
    pub(crate) fn poll_player(&mut self, services: &Services) -> bool {
        let mut has_changed = false;

        while let Some(event) = self.player.as_ref().and_then(Player::next_event) {
            has_changed = true;
            match event {
                PlayerEvent::Started if self.playback != Playback::Paused => {
                    self.failures = 0;
                    self.playback = Playback::Playing;
                }
                PlayerEvent::Started
                | PlayerEvent::Buffering(_)
                | PlayerEvent::VideoSize { .. } => {}
                PlayerEvent::Ended(reason) => self.recover(reason, services),
            }
        }

        // 有新画面时要重画, 见 `Player::take_new_frame`
        if self.player.as_mut().is_some_and(Player::take_new_frame) {
            has_changed = true;
        }

        has_changed
    }

    /// 更新直播间信息, 并按是否开播开始或停止播放
    fn update_room(&mut self, room: Room, services: &Services) {
        let is_live = room.is_live;
        self.room_id = room.id;
        self.room = Some(room);

        if !is_live {
            self.go_offline();
        } else if self.playback == Playback::Offline
            || (self.player.is_none()
                && !matches!(self.playback, Playback::Paused | Playback::Unavailable(_)))
        {
            self.refresh(services);
        }
    }

    /// 处理弹幕和直播间状态的变化, 界面状态有变化时返回 `true`
    fn handle_event(&mut self, event: LiveEvent, services: &Services) -> bool {
        match event {
            LiveEvent::Danmaku(danmaku) => {
                self.danmaku.remove_expired();
                self.danmaku.push(danmaku)
            }
            LiveEvent::SuperChat(chat) => {
                self.danmaku.remove_expired();
                self.danmaku.push_super_chat(&chat)
            }
            // 免费礼物太多, 会刷满屏幕, 只显示花钱的
            LiveEvent::Gift(gift) if gift.is_paid => {
                self.danmaku.remove_expired();
                self.danmaku.push_gift(&gift)
            }
            LiveEvent::Gift(_) => false,
            LiveEvent::LiveStarted => {
                let mut changed = false;
                if let Some(room) = &mut self.room
                    && !room.is_live
                {
                    room.is_live = true;
                    changed = true;
                }
                if self.playback == Playback::Offline {
                    self.refresh(services);
                    changed = true;
                }
                changed
            }
            LiveEvent::LiveEnded => {
                let mut changed = self.playback != Playback::Offline;
                if let Some(room) = &mut self.room
                    && room.is_live
                {
                    room.is_live = false;
                    changed = true;
                }
                self.go_offline();
                changed
            }
            LiveEvent::RoomChanged { title } => {
                if let Some(room) = &mut self.room
                    && room.title != title
                {
                    room.title = title;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// 停止播放并释放播放器
    fn go_offline(&mut self) {
        self.playback = Playback::Offline;
        self.started_at = None;
        self.stream_request = None;
        self.player = None;
    }

    /// 用新的地址开始播放
    fn play(&mut self, streams: Streams, services: &Services) {
        self.started_at = streams.started_at;
        self.options = streams.options;
        self.current_quality = Some(streams.current);
        self.backup_urls = streams.urls;
        self.backup_urls.reverse();

        if !self.play_next_url(services) {
            self.reconnect("没有可用的播放地址".to_owned(), services);
        }
    }

    /// 播放下一个备用地址, 没有可用的就返回 `false`
    fn play_next_url(&mut self, services: &Services) -> bool {
        let Some(url) = self.backup_urls.pop() else {
            return false;
        };

        if self.player.is_none() {
            let options = PlayerOptions {
                is_muted: self.is_muted,
                volume: self.master.scale(self.volume),
            };
            match Player::new(options, services.background.waker()) {
                Ok(player) => {
                    player.set_size(self.size.0, self.size.1);
                    self.player = Some(player);
                }
                Err(error) => {
                    tracing::error!("创建播放器失败：{error}");
                    return false;
                }
            }
        }

        if let Some(player) = &self.player {
            player.set_paused(false);
            player.load(Source {
                url,
                headers: vec![
                    ("User-Agent".to_owned(), USER_AGENT.to_owned()),
                    ("Referer".to_owned(), REFERER.to_owned()),
                ],
            });
        }

        true
    }

    /// 播放中断后先换备用地址, 都不行再重新获取
    fn recover(&mut self, reason: EndReason, services: &Services) {
        let reason = match reason {
            EndReason::Finished => "直播流中断".to_owned(),
            EndReason::Failed(error) => error.to_string(),
            // 缺少 libmpv 时每次重建播放器都会失败, 不再重试
            EndReason::Crashed(error @ PlayerError::Library { .. }) => {
                tracing::error!("播放器不可用：{error}");
                self.player = None;
                self.stream_request = None;
                self.playback = Playback::Unavailable(error.to_string());
                return;
            }
            EndReason::Crashed(error) => {
                self.player = None;
                error.to_string()
            }
        };
        tracing::warn!("播放中断：{reason}");

        // 暂停期间服务器会断开连接, 继续播放时会重新获取地址
        if matches!(self.playback, Playback::Paused | Playback::Offline) {
            return;
        }

        if !self.play_next_url(services) {
            self.reconnect(reason, services);
        }
    }

    /// 记录失败原因, 等待一段时间后重新获取地址
    ///
    /// 暂停或未开播时什么也不做
    fn reconnect(&mut self, reason: String, services: &Services) {
        if matches!(self.playback, Playback::Paused | Playback::Offline) {
            return;
        }

        let delay = watch::retry_delay(self.failures);
        self.failures += 1;
        self.playback = Playback::Reconnecting(reason);
        self.request_streams(delay, services);
    }

    /// 等待 `delay` 后获取播放地址, 取消还没完成的请求
    fn request_streams(&mut self, delay: Duration, services: &Services) {
        self.requested_quality = self.wanted_quality();
        let request = watch::fetch_streams(
            services.client.clone(),
            self.room_id,
            self.requested_quality,
            delay,
            self.id,
            services.background.outbox(),
        );
        self.stream_request = Some(services.background.spawn(request));
    }

    /// 正在播放或即将播放
    fn is_active(&self) -> bool {
        matches!(self.playback, Playback::Loading | Playback::Playing) && self.room.is_some()
    }

    /// 现在应该使用的清晰度
    fn wanted_quality(&self) -> Quality {
        self.chosen_quality
            .unwrap_or_else(|| automatic_quality(self.size.1))
    }

    /// 把音量和静音状态告诉播放器
    fn apply_volume(&self) {
        if let Some(player) = &self.player {
            player.set_volume(self.master.scale(self.volume));
            player.set_muted(self.is_muted);
        }
    }
}

/// 启动跟踪直播间的任务
fn spawn_watch(id: LiveId, room_id: u64, services: &Services) -> Task {
    let watch = watch::watch(
        services.client.clone(),
        room_id,
        id,
        services.background.outbox(),
    );

    services.background.spawn(watch)
}

/// 按窗格高度选择清晰度, 高度为 0 表示还不知道大小
fn automatic_quality(height: u32) -> Quality {
    AUTOMATIC_QUALITIES
        .iter()
        .find(|(limit, _)| height <= *limit)
        .map_or(ORIGINAL_QUALITY, |(_, quality)| *quality)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_quality_grows_with_pane_height() {
        let qualities = [360, 400, 401, 800, 1080].map(|height| automatic_quality(height).0);
        assert_eq!(qualities, [150, 150, 250, 250, 10_000]);
    }
}
