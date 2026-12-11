//! 播放线程: 执行命令, 转发事件, 渲染画面
//!
//! 没事时一直休眠, 由界面的命令或 libmpv 的回调唤醒

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rune::{NativeSurface, Waker};

use super::fit::fitted;
use super::{EndReason, PlayerEvent, PlayerOptions, SharedStats, Source};
use crate::error::PlayerError;
use crate::mpv::{Mpv, MpvEvent};
use crate::video_output::VideoOutput;

/// 音量的上限
const MAX_VOLUME: u8 = 100;

/// 还不知道窗格大小时使用的画面大小
const INITIAL_SIZE: (u32, u32) = (640, 360);

/// mpv 自带的界面, 脚本和系统集成
///
/// 每项都会让每路多一个线程, 而这些功能由我们自己做
const UNUSED_FEATURES: [&str; 13] = [
    "terminal",
    "osc",
    "load-scripts",
    "load-console",
    "load-stats-overlay",
    "load-commands",
    "load-select",
    "load-positioning",
    "load-context-menu",
    "load-auto-profiles",
    "media-controls",
    "drag-and-drop",
    "input-default-bindings",
];

/// 拖动分隔线时大小一直在变, 停下来再重建纹理
///
/// 期间由 Rune 缩放旧画面; 纹理和视频比例一致, 缩放出来的画面跟着窗格变大变小
const RESIZE_DELAY: Duration = Duration::from_millis(120);

/// 没有空闲纹理时, 隔这么久再试一次重画
const REDRAW_DELAY: Duration = Duration::from_millis(16);

/// 界面线程发来的命令
pub(super) enum Command {
    /// 播放新的内容, 替换原来的
    Load(Source),

    /// 停止播放并清空画面
    Stop,

    /// 暂停或继续
    SetPaused(bool),

    /// 设置音量
    SetVolume(u8),

    /// 静音或取消
    SetMuted(bool),

    /// 设置画面的像素大小
    SetSize(u32, u32),

    /// 结束播放线程
    Quit,
}

/// 把事件送回界面线程并唤醒它
pub(super) struct Notifier {
    /// 事件的发送端
    events: Sender<PlayerEvent>,

    /// 唤醒界面线程的函数
    waker: Waker,
}

impl Notifier {
    /// 创建通知器, 每次发送后都会调用 `waker`
    pub(super) fn new(events: Sender<PlayerEvent>, waker: Waker) -> Self {
        Self { events, waker }
    }

    /// 发送事件并唤醒界面
    pub(super) fn send(&self, event: PlayerEvent) {
        // 接收端没了说明播放器已经被丢弃, 不需要再通知
        if self.events.send(event).is_ok() {
            (self.waker)();
        }
    }
}

/// 播放线程的全部状态
pub(super) struct Worker<'a> {
    // 字段按声明顺序释放: mpv 要先于它使用的显卡设备
    /// libmpv 实例
    mpv: Mpv,

    /// 画面的输出
    output: VideoOutput,

    /// 界面发来的命令
    commands: Receiver<Command>,

    /// 把事件送回界面
    notifier: &'a Notifier,

    /// 界面显示画面的地方
    surface: NativeSurface,

    /// 和界面共用的统计
    stats: Arc<SharedStats>,

    /// 窗格占的像素大小, 纹理按视频比例放进去
    area: (u32, u32),

    /// 到这个时间按 `area` 和视频大小重建纹理, 没有要做的缩放时为空
    resize_due: Option<Instant>,

    /// 没有新画面也要重画一次
    needs_redraw: bool,

    /// libmpv 报告的视频大小, 宽和高分开到达
    video_size: (i64, i64),

    /// 已经通知界面的视频大小
    reported_size: (i64, i64),
}

impl<'a> Worker<'a> {
    /// 在当前线程启动 libmpv
    pub(super) fn new(
        options: PlayerOptions,
        commands: Receiver<Command>,
        notifier: &'a Notifier,
        surface: NativeSurface,
        stats: Arc<SharedStats>,
    ) -> Result<Self, PlayerError> {
        let output = VideoOutput::new(INITIAL_SIZE)?;
        let volume = options.volume.min(MAX_VOLUME).to_string();
        let mut mpv_options = vec![
            ("vo", "libmpv"),
            ("hwdec", "d3d11va"),
            // 默认的高质量缩放很费显卡; 保留正确缩小, 否则小窗格里的文字会闪
            ("profile", "fast"),
            ("correct-downscaling", "yes"),
            // 画面由界面按刷新率显示, 不需要 mpv 提前 50 毫秒准备
            ("video-timing-offset", "0"),
            ("volume-max", "100"),
            ("volume", volume.as_str()),
            ("mute", yes_or_no(options.is_muted)),
            ("network-timeout", "12"),
            // 默认每路最多预读 150 MiB, 12 路会占掉太多内存
            ("demuxer-max-bytes", "32MiB"),
            // 不需要回看; mpv 默认还会把没用完的预读额度让给回看缓存, 所以两项都要关
            ("demuxer-max-back-bytes", "0"),
            ("demuxer-donate-buffer", "no"),
        ];
        mpv_options.extend(UNUSED_FEATURES.map(|name| (name, "no")));
        let mpv = Mpv::new(Arc::clone(output.device()), thread::current(), &mpv_options)?;

        Ok(Self {
            mpv,
            output,
            commands,
            notifier,
            surface,
            stats,
            area: INITIAL_SIZE,
            resize_due: None,
            needs_redraw: false,
            video_size: (0, 0),
            reported_size: (0, 0),
        })
    }

    /// 一直运行到收到退出命令, 或者播放器出现无法恢复的错误
    pub(super) fn run(mut self) -> Result<(), PlayerError> {
        loop {
            while let Ok(command) = self.commands.try_recv() {
                if matches!(command, Command::Quit) {
                    return Ok(());
                }

                self.execute(command)?;
            }

            self.handle_events();
            self.apply_resize()?;
            self.draw()?;
            self.wait();
        }
    }

    /// 执行一条命令
    fn execute(&mut self, command: Command) -> Result<(), PlayerError> {
        match command {
            Command::Load(source) => self.load(&source),
            Command::Stop => self.stop(),
            Command::SetPaused(value) => self.mpv.command(&["set", "pause", yes_or_no(value)]),
            Command::SetMuted(value) => self.mpv.command(&["set", "mute", yes_or_no(value)]),
            Command::SetVolume(value) => {
                // mpv 允许超过 100 的软件增益, 会破音, 所以在这里截断
                let volume = value.min(MAX_VOLUME).to_string();

                self.mpv.command(&["set", "volume", &volume])
            }
            Command::SetSize(width, height) => {
                self.area = (width, height);
                self.resize_due = Some(Instant::now() + RESIZE_DELAY);

                Ok(())
            }
            // 在 `run` 里已经处理
            Command::Quit => Ok(()),
        }
    }

    /// 设置请求头并开始播放
    fn load(&self, source: &Source) -> Result<(), PlayerError> {
        self.mpv
            .command(&["change-list", "http-header-fields", "clr", ""])?;

        // 用 append 逐个添加, 值里的逗号才不会被当成分隔符
        for (name, value) in &source.headers {
            let header = format!("{name}: {value}");
            self.mpv
                .command(&["change-list", "http-header-fields", "append", &header])?;
        }

        self.mpv.command(&["loadfile", &source.url, "replace"])
    }

    /// 停止播放并清空画面
    fn stop(&mut self) -> Result<(), PlayerError> {
        self.surface.clear();
        self.video_size = (0, 0);
        self.reported_size = (0, 0);

        self.mpv.command(&["stop"])
    }

    /// 转发 libmpv 的事件, 并更新统计
    fn handle_events(&mut self) {
        while let Some(event) = self.mpv.next_event() {
            match event {
                MpvEvent::PlaybackStarted => self.notifier.send(PlayerEvent::Started),
                MpvEvent::Finished => {
                    self.notifier.send(PlayerEvent::Ended(EndReason::Finished));
                }
                MpvEvent::Failed(error) => {
                    self.notifier
                        .send(PlayerEvent::Ended(EndReason::Failed(error)));
                }
                MpvEvent::Buffering(value) => self.notifier.send(PlayerEvent::Buffering(value)),
                MpvEvent::Width(width) => self.video_size.0 = width,
                MpvEvent::Height(height) => self.video_size.1 = height,
                MpvEvent::OutputDrops(count) => {
                    self.stats
                        .output_drops
                        .store(count.unsigned_abs(), Ordering::Relaxed);
                }
                MpvEvent::DecoderDrops(count) => {
                    self.stats
                        .decoder_drops
                        .store(count.unsigned_abs(), Ordering::Relaxed);
                }
                MpvEvent::HardwareDecoder(name) => {
                    let name = name.filter(|name| name != "no" && !name.is_empty());
                    *self
                        .stats
                        .hardware_decoder
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = name;
                }
            }
        }

        self.report_video_size();
    }

    /// 宽和高是两个事件, 等这一批都处理完再通知, 避免出现新宽旧高
    fn report_video_size(&mut self) {
        if self.video_size == self.reported_size {
            return;
        }

        let (Ok(width), Ok(height)) = (
            u32::try_from(self.video_size.0),
            u32::try_from(self.video_size.1),
        ) else {
            return;
        };

        self.reported_size = self.video_size;
        self.notifier.send(PlayerEvent::VideoSize { width, height });

        // 视频比例变了, 纹理马上跟着变; 已经在等缩放时不提前
        self.resize_due.get_or_insert_with(Instant::now);
    }

    /// 大小稳定后重建输出
    fn apply_resize(&mut self) -> Result<(), PlayerError> {
        let now = Instant::now();
        if self.resize_due.take_if(|due| *due <= now).is_none() {
            return Ok(());
        }

        let video = (
            u32::try_from(self.reported_size.0).unwrap_or(0),
            u32::try_from(self.reported_size.1).unwrap_or(0),
        );
        self.output.resize(fitted(video, self.area))?;
        // 暂停时 mpv 不会再给新画面, 要主动按新大小重画; 还没有视频时不画, 免得盖上黑底
        self.needs_redraw = self.reported_size != (0, 0);

        Ok(())
    }

    /// 有新画面或需要重画时渲染一次, 没有空闲纹理就跳过
    fn draw(&mut self) -> Result<(), PlayerError> {
        let has_new_frame = self.mpv.has_new_frame();
        if !has_new_frame && !self.needs_redraw {
            return Ok(());
        }

        if self.output.present(&self.mpv, &self.surface)? {
            self.needs_redraw = false;
            self.stats.presented.fetch_add(1, Ordering::Relaxed);
        } else if has_new_frame {
            self.mpv.skip_frame()?;
            self.stats.skipped.fetch_add(1, Ordering::Relaxed);
        }

        Ok(())
    }

    /// 睡到有命令, 事件, 新画面, 或者到了该重建纹理的时间
    fn wait(&self) {
        let resize_delay = self
            .resize_due
            .map(|due| due.saturating_duration_since(Instant::now()));
        let redraw_delay = self.needs_redraw.then_some(REDRAW_DELAY);

        match resize_delay.into_iter().chain(redraw_delay).min() {
            Some(delay) => thread::park_timeout(delay),
            None => thread::park(),
        }
    }
}

/// mpv 选项里的布尔值
fn yes_or_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}
