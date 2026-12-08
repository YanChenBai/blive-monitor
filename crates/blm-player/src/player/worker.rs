//! 播放线程：执行命令、转发事件、渲染画面。
//!
//! 没事时一直休眠，由界面的命令或 libmpv 的回调唤醒。

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rune::{NativeSurface, Waker};

use super::{EndReason, PlayerEvent, PlayerOptions, PlayerStats, Source};
use crate::error::PlayerError;
use crate::mpv::{Mpv, MpvEvent};
use crate::video_output::VideoOutput;

const MAX_VOLUME: u8 = 100;
const INITIAL_SIZE: (u32, u32) = (640, 360);

/// mpv 自带的界面、脚本和系统集成。每项都会让每路多一个线程，而这些功能由我们自己做。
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

/// 拖动分隔线时大小一直在变，停下来再重建纹理。期间由 Rune 缩放旧画面。
const RESIZE_DELAY: Duration = Duration::from_millis(120);

/// 没有空闲纹理时，隔这么久再试一次重画。
const REDRAW_DELAY: Duration = Duration::from_millis(16);

/// 界面线程发来的命令。
pub(super) enum Command {
    Load(Source),
    Stop,
    SetPaused(bool),
    SetVolume(u8),
    SetMuted(bool),
    SetSize(u32, u32),
    Quit,
}

/// 把事件送回界面线程并唤醒它。
pub(super) struct Notifier {
    events: Sender<PlayerEvent>,
    waker: Waker,
}

impl Notifier {
    pub(super) fn new(events: Sender<PlayerEvent>, waker: Waker) -> Self {
        Self { events, waker }
    }

    pub(super) fn send(&self, event: PlayerEvent) {
        // 接收端没了说明播放器已经被丢弃，不需要再通知
        if self.events.send(event).is_ok() {
            (self.waker)();
        }
    }
}

/// 播放线程的全部状态。
pub(super) struct Worker<'a> {
    // 字段按声明顺序释放：mpv 要先于它使用的显卡设备
    mpv: Mpv,
    output: VideoOutput,
    commands: Receiver<Command>,
    notifier: &'a Notifier,
    surface: NativeSurface,
    stats: Arc<Mutex<PlayerStats>>,
    pending_resize: Option<PendingResize>,
    needs_redraw: bool,
    video_size: (i64, i64),
    reported_size: (i64, i64),
}

impl<'a> Worker<'a> {
    pub(super) fn new(
        options: PlayerOptions,
        commands: Receiver<Command>,
        notifier: &'a Notifier,
        surface: NativeSurface,
        stats: Arc<Mutex<PlayerStats>>,
    ) -> Result<Self, PlayerError> {
        let output = VideoOutput::new(INITIAL_SIZE)?;
        let volume = options.volume.min(MAX_VOLUME).to_string();
        let mut mpv_options = vec![
            ("vo", "libmpv"),
            ("hwdec", "d3d11va"),
            // 默认的高质量缩放很费显卡。保留正确缩小，否则小窗格里的文字会闪
            ("profile", "fast"),
            ("correct-downscaling", "yes"),
            // 画面由界面按刷新率显示，不需要 mpv 提前 50 毫秒准备
            ("video-timing-offset", "0"),
            ("volume-max", "100"),
            ("volume", volume.as_str()),
            ("mute", yes_or_no(options.is_muted)),
            ("network-timeout", "12"),
            // 默认每路最多预读 150 MiB，12 路会占掉太多内存
            ("demuxer-max-bytes", "32MiB"),
            // 不需要回看。mpv 默认还会把没用完的预读额度让给回看缓存，所以两项都要关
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
            pending_resize: None,
            needs_redraw: false,
            video_size: (0, 0),
            reported_size: (0, 0),
        })
    }

    /// 一直运行到收到退出命令，或者播放器出现无法恢复的错误。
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

    fn execute(&mut self, command: Command) -> Result<(), PlayerError> {
        match command {
            Command::Load(source) => self.load(&source),
            Command::Stop => self.stop(),
            Command::SetPaused(value) => self.mpv.command(&["set", "pause", yes_or_no(value)]),
            Command::SetMuted(value) => self.mpv.command(&["set", "mute", yes_or_no(value)]),
            Command::SetVolume(value) => {
                // mpv 允许超过 100 的软件增益，会破音，所以在这里截断
                let volume = value.min(MAX_VOLUME).to_string();

                self.mpv.command(&["set", "volume", &volume])
            }
            Command::SetSize(width, height) => {
                let due = Instant::now() + RESIZE_DELAY;
                self.pending_resize = Some(PendingResize {
                    size: (width, height),
                    due,
                });

                Ok(())
            }
            // 在 `run` 里已经处理
            Command::Quit => Ok(()),
        }
    }

    fn load(&self, source: &Source) -> Result<(), PlayerError> {
        self.mpv
            .command(&["change-list", "http-header-fields", "clr", ""])?;

        // 用 append 逐个添加，值里的逗号才不会被当成分隔符
        for (name, value) in &source.headers {
            let header = format!("{name}: {value}");
            self.mpv
                .command(&["change-list", "http-header-fields", "append", &header])?;
        }

        self.mpv.command(&["loadfile", &source.url, "replace"])
    }

    fn stop(&mut self) -> Result<(), PlayerError> {
        self.surface.clear();
        self.video_size = (0, 0);
        self.reported_size = (0, 0);

        self.mpv.command(&["stop"])
    }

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
                    self.update_stats(|stats| stats.output_drops = count.unsigned_abs());
                }
                MpvEvent::DecoderDrops(count) => {
                    self.update_stats(|stats| stats.decoder_drops = count.unsigned_abs());
                }
                MpvEvent::HardwareDecoder(name) => {
                    let name = name.filter(|name| name != "no" && !name.is_empty());
                    self.update_stats(|stats| stats.hardware_decoder = name);
                }
            }
        }

        self.report_video_size();
    }

    /// 宽和高是两个事件，等这一批都处理完再通知，避免出现新宽旧高。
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
    }

    fn apply_resize(&mut self) -> Result<(), PlayerError> {
        let now = Instant::now();
        let Some(pending) = self.pending_resize.take_if(|pending| pending.due <= now) else {
            return Ok(());
        };

        self.output.resize(pending.size)?;
        // 暂停时 mpv 不会再给新画面，要主动按新大小重画；还没有视频时不画，免得盖上黑底
        self.needs_redraw = self.reported_size != (0, 0);

        Ok(())
    }

    fn draw(&mut self) -> Result<(), PlayerError> {
        let has_new_frame = self.mpv.has_new_frame();
        if !has_new_frame && !self.needs_redraw {
            return Ok(());
        }

        if self.output.present(&self.mpv, &self.surface)? {
            self.needs_redraw = false;
            self.update_stats(|stats| stats.presented += 1);
        } else if has_new_frame {
            self.mpv.skip_frame()?;
            self.update_stats(|stats| stats.skipped += 1);
        }

        Ok(())
    }

    /// 睡到有命令、事件、新画面，或者到了该重建纹理的时间。
    fn wait(&self) {
        let resize_delay = self
            .pending_resize
            .as_ref()
            .map(|pending| pending.due.saturating_duration_since(Instant::now()));
        let redraw_delay = self.needs_redraw.then_some(REDRAW_DELAY);

        match resize_delay.into_iter().chain(redraw_delay).min() {
            Some(delay) => thread::park_timeout(delay),
            None => thread::park(),
        }
    }

    fn update_stats(&self, update: impl FnOnce(&mut PlayerStats)) {
        update(&mut self.stats.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

struct PendingResize {
    size: (u32, u32),
    due: Instant,
}

fn yes_or_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}
