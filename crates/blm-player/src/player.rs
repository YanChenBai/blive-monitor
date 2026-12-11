//! 播放器的公开接口
//!
//! 每个播放器一个线程, libmpv 的调用全部在里面, 界面线程只收发消息

mod fit;
mod worker;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, Thread};

use rune::{NativeSurface, Waker};

use self::worker::{Command, Notifier, Worker};
use crate::error::PlayerError;

/// 创建播放器时的声音状态
#[derive(Clone, Copy, Debug)]
pub struct PlayerOptions {
    /// 是否静音
    pub is_muted: bool,

    /// 音量, 0 到 100
    pub volume: u8,
}

/// 要播放的地址
#[derive(Clone)]
pub struct Source {
    /// 媒体地址
    pub url: String,

    /// 请求时附加的 HTTP 头
    pub headers: Vec<(String, String)>,
}

/// 播放器通知界面的事件
#[derive(Debug)]
pub enum PlayerEvent {
    /// 开始出画, 或者跳转后恢复播放
    Started,

    /// 开始或结束缓冲
    Buffering(bool),

    /// 画面的原始大小变了
    VideoSize {
        /// 宽, 像素
        width: u32,

        /// 高, 像素
        height: u32,
    },

    /// 播放结束
    Ended(EndReason),
}

/// 播放结束的原因
#[derive(Debug)]
pub enum EndReason {
    /// 内容放完了, 直播则是主播下播或连接断开
    Finished,

    /// 这个地址放不了, 可以再次 `load`
    Failed(PlayerError),

    /// 播放器自身不可用, 需要重新创建
    Crashed(PlayerError),
}

/// 播放器的累计统计, 用来排查卡顿
#[derive(Clone, Debug, Default)]
pub struct PlayerStats {
    /// 交给界面的画面数
    pub presented: u64,

    /// 因为界面没读完而丢掉的画面数
    pub skipped: u64,

    /// libmpv 因为来不及显示而丢掉的画面数
    pub output_drops: u64,

    /// 解码器因为来不及解码而丢掉的画面数
    pub decoder_drops: u64,

    /// 正在使用的硬件解码方式, 软件解码时为 `None`
    pub hardware_decoder: Option<String>,
}

/// 播放线程和界面共用的原子统计, 避免每帧渲染加锁
#[derive(Default)]
pub(super) struct SharedStats {
    /// 交给界面的画面数
    pub(super) presented: AtomicU64,

    /// 因为界面没读完而丢掉的画面数
    pub(super) skipped: AtomicU64,

    /// libmpv 因为来不及显示而丢掉的画面数
    pub(super) output_drops: AtomicU64,

    /// 解码器因为来不及解码而丢掉的画面数
    pub(super) decoder_drops: AtomicU64,

    /// 正在使用的硬件解码方式, 软件解码时为 `None`
    pub(super) hardware_decoder: Mutex<Option<String>>,
}

impl SharedStats {
    /// 导出当前的统计快照
    fn snapshot(&self) -> PlayerStats {
        PlayerStats {
            presented: self.presented.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            output_drops: self.output_drops.load(Ordering::Relaxed),
            decoder_drops: self.decoder_drops.load(Ordering::Relaxed),
            hardware_decoder: self
                .hardware_decoder
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }
}

/// 一个播放器
///
/// 丢弃后在后台停止并释放, 不阻塞界面
pub struct Player {
    /// 发给播放线程的命令
    commands: Sender<Command>,

    /// 播放线程送回的事件
    events: Receiver<PlayerEvent>,

    /// 播放线程, 发送命令后唤醒它
    thread: Thread,

    /// 界面显示画面的地方
    surface: NativeSurface,

    /// 和播放线程共用的统计
    stats: Arc<SharedStats>,

    /// 上次 [`Player::take_new_frame`] 时已经交给界面的画面数
    seen_frames: u64,
}

impl Player {
    /// 创建播放器
    ///
    /// 有新画面或新事件时调用 `waker`
    ///
    /// libmpv 在后台启动, 启动失败时收到 [`EndReason::Crashed`]
    ///
    /// # Errors
    ///
    /// 系统无法创建线程时返回错误
    pub fn new(options: PlayerOptions, waker: Waker) -> Result<Self, PlayerError> {
        let (commands, incoming) = mpsc::channel();
        let (outgoing, events) = mpsc::channel();
        let stats = Arc::new(SharedStats::default());
        let surface = NativeSurface::new();
        surface.set_waker(waker.clone());

        let notifier = Notifier::new(outgoing, waker);
        let worker_surface = surface.clone();
        let worker_stats = Arc::clone(&stats);
        let handle = thread::Builder::new()
            .name("blm-player".to_owned())
            .spawn(move || {
                let result =
                    Worker::new(options, incoming, &notifier, worker_surface, worker_stats)
                        .and_then(Worker::run);

                if let Err(error) = result {
                    notifier.send(PlayerEvent::Ended(EndReason::Crashed(error)));
                }
            })
            .map_err(PlayerError::Thread)?;

        Ok(Self {
            commands,
            events,
            thread: handle.thread().clone(),
            surface,
            stats,
            seen_frames: 0,
        })
    }

    /// 播放新地址, 替换正在播放的内容
    pub fn load(&self, source: Source) {
        self.send(Command::Load(source));
    }

    /// 停止播放并清空画面, 播放器可以继续使用
    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// 暂停或继续
    pub fn set_paused(&self, is_paused: bool) {
        self.send(Command::SetPaused(is_paused));
    }

    /// 设置音量, 超过 100 按 100 处理
    pub fn set_volume(&self, volume: u8) {
        self.send(Command::SetVolume(volume));
    }

    /// 静音或取消静音
    pub fn set_muted(&self, is_muted: bool) {
        self.send(Command::SetMuted(is_muted));
    }

    /// 告诉播放器画面占多少物理像素, 按这个大小渲染
    pub fn set_size(&self, width: u32, height: u32) {
        self.send(Command::SetSize(width.max(1), height.max(1)));
    }

    /// 取出下一个事件, 没有时返回 `None`
    #[must_use]
    pub fn next_event(&self) -> Option<PlayerEvent> {
        self.events.try_recv().ok()
    }

    /// 用来显示画面的表面, 传给 `El::native_surface`
    #[must_use]
    pub fn surface(&self) -> &NativeSurface {
        &self.surface
    }

    /// 上次调用之后有没有交给界面新画面
    ///
    /// 新画面只唤醒界面, 不会让 Rune 重画: 窗口空闲时 Rune 只问 `poll` 有没有变化, 回答没有就
    /// 不画. 平时画面靠别的动静顺带画出来, 拖动窗口时这些动静停了, 画面就卡住, 所以 `poll`
    /// 要在有新画面时回答有变化
    pub fn take_new_frame(&mut self) -> bool {
        let presented = self.stats.presented.load(Ordering::Relaxed);
        let is_new = presented != self.seen_frames;
        self.seen_frames = presented;

        is_new
    }

    /// 当前的累计统计
    #[must_use]
    pub fn stats(&self) -> PlayerStats {
        self.stats.snapshot()
    }

    /// 发送命令并唤醒播放线程
    fn send(&self, command: Command) {
        // 线程已经退出时发送会失败, 原因已经通过 `Crashed` 事件通知过
        if self.commands.send(command).is_ok() {
            self.thread.unpark();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::Quit);
    }
}
