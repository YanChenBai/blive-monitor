//! 12 路同时播放的压力测试
//!
//! 每 10 秒在日志里输出界面帧间隔和所有播放器的累计统计
//!
//! - 参数是播放地址, 不足 12 个时循环使用
//! - `--cycle` 每隔一段时间自动切换布局
//! - `--panes=4` 改变路数

use std::time::{Duration, Instant};

use blm_player::{EndReason, Player, PlayerEvent, PlayerOptions, Source};
use rune::{
    App, AppSpec, Color, Cx, Easing, El, LoopSpec, SurfaceFit, Tx, Waker, col, el, row, text,
};

/// 最多同时播放多少路
const MAX_PANES: usize = 12;

/// 每个窗格的弹幕行数
const DANMAKU_PER_PANE: u8 = 8;

/// 每行弹幕的高度
const DANMAKU_LINE_HEIGHT: f32 = 24.0;

/// 窗口的初始大小
const WINDOW_SIZE: (f32, f32) = (1600.0, 900.0);

/// 输出统计的间隔
const REPORT_INTERVAL: Duration = Duration::from_secs(10);

/// 中断后多久重新连接
const RETRY_DELAY: Duration = Duration::from_secs(10);

/// 自动切换布局的间隔
const CYCLE_INTERVAL: Duration = Duration::from_secs(20);

/// 请求直播流使用的 `User-Agent`
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";

/// 窗格的排列方式
#[derive(Clone, Copy)]
enum Arrangement {
    /// 大小相同
    Even,

    /// 第一个放大, 其余围在右侧和底部
    OneLarge,
}

/// 一路播放和它的计数
struct Pane {
    /// 播放器
    player: Player,

    /// 按钮被点了几次, 用来检查界面能否响应
    clicks: u32,

    /// 中断过几次
    restarts: u32,

    /// 是否正在播放
    is_playing: bool,

    /// 什么时候重新连接, 不需要时为空
    retry_at: Option<Instant>,
}

/// 压力测试的状态
struct Monitor {
    /// 命令行给出的地址, 不够时重复使用
    urls: Vec<String>,

    /// 要播放多少路
    pane_count: usize,

    /// 已经创建的窗格
    panes: Vec<Pane>,

    /// 唤醒界面的函数, 窗口打开后才有
    waker: Option<Waker>,

    /// 当前的排列方式
    arrangement: Arrangement,

    /// 是否定时切换排列方式
    is_cycling: bool,

    /// 上次切换的时间
    cycled_at: Instant,

    /// 上次输出统计的时间
    reported_at: Instant,

    /// 上一帧的时间
    polled_at: Instant,

    /// 这段时间里每一帧的间隔, 单位是毫秒
    intervals_ms: Vec<f64>,
}

impl Monitor {
    /// 从命令行读取地址和选项
    fn new() -> Self {
        let (flags, urls): (Vec<_>, Vec<_>) = rune::extra_args()
            .to_vec()
            .into_iter()
            .partition(|argument| argument.starts_with("--"));
        let pane_count = flags
            .iter()
            .find_map(|flag| flag.strip_prefix("--panes=")?.parse().ok())
            .unwrap_or(MAX_PANES)
            .min(MAX_PANES);
        let now = Instant::now();

        Self {
            urls,
            pane_count,
            panes: Vec::new(),
            waker: None,
            arrangement: Arrangement::Even,
            is_cycling: flags.iter().any(|flag| flag == "--cycle"),
            cycled_at: now,
            reported_at: now,
            polled_at: now,
            intervals_ms: Vec::new(),
        }
    }

    /// 创建所有播放器并开始播放
    fn start(&mut self) {
        let Some(waker) = &self.waker else {
            return;
        };

        let urls: Vec<_> = self.urls.iter().cycle().take(self.pane_count).collect();
        for url in urls {
            let options = PlayerOptions {
                is_muted: true,
                volume: 50,
            };
            match Player::new(options, waker.clone()) {
                Ok(player) => {
                    player.load(source(url));
                    self.panes.push(Pane {
                        player,
                        clicks: 0,
                        restarts: 0,
                        is_playing: false,
                        retry_at: None,
                    });
                }
                Err(error) => tracing::error!("创建播放器失败：{error}"),
            }
        }
    }

    /// 处理播放器的事件, 有变化时返回 `true`
    fn handle_events(&mut self) -> bool {
        let mut has_changed = false;

        for (index, pane) in self.panes.iter_mut().enumerate() {
            while let Some(event) = pane.player.next_event() {
                has_changed = true;
                match event {
                    PlayerEvent::Started => pane.is_playing = true,
                    PlayerEvent::Buffering(value) => pane.is_playing = !value,
                    PlayerEvent::VideoSize { width, height } => {
                        tracing::info!("窗格 {index}：{width}×{height}");
                    }
                    PlayerEvent::Ended(EndReason::Crashed(error)) => {
                        pane.is_playing = false;
                        tracing::error!("窗格 {index} 不可用：{error}");
                    }
                    PlayerEvent::Ended(reason) => {
                        pane.is_playing = false;
                        pane.restarts += 1;
                        pane.retry_at = Some(Instant::now() + RETRY_DELAY);
                        tracing::warn!("窗格 {index} 中断：{reason:?}");
                    }
                }
            }
        }

        has_changed
    }

    /// 下播后地址会一直失败, 隔一段时间再试, 不能连续请求服务器
    fn retry(&mut self, now: Instant) {
        for (pane, url) in self.panes.iter_mut().zip(self.urls.iter().cycle()) {
            if pane.retry_at.take_if(|retry_at| *retry_at <= now).is_some() {
                pane.player.load(source(url));
            }
        }
    }

    /// 换成另一种排列方式
    fn toggle_arrangement(&mut self) {
        self.arrangement = match self.arrangement {
            Arrangement::Even => Arrangement::OneLarge,
            Arrangement::OneLarge => Arrangement::Even,
        };
    }

    /// 输出帧间隔和播放器的统计, 然后重新计时
    fn report(&mut self) {
        self.intervals_ms.sort_by(f64::total_cmp);
        let intervals = &self.intervals_ms;
        let percentile = |percent: usize| {
            intervals
                .get(intervals.len() * percent / 100)
                .copied()
                .unwrap_or_default()
        };
        let longest = intervals.last().copied().unwrap_or_default();
        let (frames, p50, p95, p99) = (
            intervals.len(),
            percentile(50),
            percentile(95),
            percentile(99),
        );

        let stats: Vec<_> = self.panes.iter().map(|pane| pane.player.stats()).collect();
        let playing = self.panes.iter().filter(|pane| pane.is_playing).count();
        let hardware = stats
            .iter()
            .filter(|stats| stats.hardware_decoder.is_some())
            .count();
        let presented: u64 = stats.iter().map(|stats| stats.presented).sum();
        let skipped: u64 = stats.iter().map(|stats| stats.skipped).sum();
        let output_drops: u64 = stats.iter().map(|stats| stats.output_drops).sum();
        let decoder_drops: u64 = stats.iter().map(|stats| stats.decoder_drops).sum();
        let restarts: u32 = self.panes.iter().map(|pane| pane.restarts).sum();
        let surface_errors = self
            .panes
            .iter()
            .filter(|pane| pane.player.surface().last_error().is_some())
            .count();

        tracing::info!(
            "frames={frames} p50={p50:.1} p95={p95:.1} p99={p99:.1} max={longest:.1} \
             playing={playing} hardware={hardware} presented={presented} skipped={skipped} \
             output_drops={output_drops} decoder_drops={decoder_drops} restarts={restarts} \
             surface_errors={surface_errors}"
        );
        self.intervals_ms.clear();
    }
}

/// 打开压力测试窗口, 参数是一个或多个直播流地址
fn main() {
    tracing_subscriber::fmt().with_ansi(false).init();

    let spec = AppSpec {
        setup: Some(|monitor: &mut Monitor, waker| monitor.waker = Some(waker)),
        poll: Some(poll),
        ..AppSpec::new("12 路压力测试", WINDOW_SIZE, Monitor::new, view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    // 播放器要用窗口所在的显卡, 所以等窗口显示之后再创建
    app.on_ready(move |_| handle.update(|monitor, _| monitor.start()))
        .run();
}

/// 每一帧执行一次: 计时, 处理事件, 重连和切换布局
fn poll(monitor: &mut Monitor, _seconds: f64, tx: &mut Tx) -> bool {
    let now = Instant::now();
    let interval = now.duration_since(monitor.polled_at);
    monitor.intervals_ms.push(interval.as_secs_f64() * 1000.0);
    monitor.polled_at = now;
    // 每一帧都进来一次, 这样两次之间的时间就是界面的帧间隔
    tx.wake_after(Duration::ZERO);

    if now.duration_since(monitor.reported_at) >= REPORT_INTERVAL {
        monitor.reported_at = now;
        monitor.report();
    }

    let mut has_changed = monitor.handle_events();
    monitor.retry(now);
    if monitor.is_cycling && now.duration_since(monitor.cycled_at) >= CYCLE_INTERVAL {
        monitor.cycled_at = now;
        monitor.toggle_arrangement();
        has_changed = true;
    }

    has_changed
}

/// 所有窗格和切换布局的按钮
fn view(monitor: &Monitor, cx: &mut Cx<Monitor>) -> El {
    let (width, height) = cx.window_size();
    let panes = monitor.panes.iter().enumerate().map(|(index, pane)| {
        let area = pane_area(monitor.arrangement, index, width, height);

        pane_view(index, pane, area)
    });

    el().w_full()
        .h_full()
        .fill(Color::BLACK)
        .children(panes)
        .child(
            button("toggle", "切换布局".to_owned(), Monitor::toggle_arrangement)
                .absolute(width - 120.0, height - 48.0),
        )
}

/// 返回 `[x, y, 宽, 高]`
#[expect(clippy::cast_precision_loss, reason = "下标小于 12")]
fn pane_area(arrangement: Arrangement, index: usize, width: f32, height: f32) -> [f32; 4] {
    match arrangement {
        Arrangement::Even => {
            let (cell_width, cell_height) = (width / 4.0, height / 3.0);
            let (column, line) = (index % 4, index / 4);

            [
                column as f32 * cell_width,
                line as f32 * cell_height,
                cell_width,
                cell_height,
            ]
        }
        Arrangement::OneLarge if index == 0 => [0.0, 0.0, width * 0.75, height * 0.75],
        Arrangement::OneLarge if index <= 4 => {
            let cell_height = height * 0.75 / 4.0;

            [
                width * 0.75,
                (index - 1) as f32 * cell_height,
                width * 0.25,
                cell_height,
            ]
        }
        Arrangement::OneLarge => {
            let cell_width = width / 7.0;

            [
                (index - 5) as f32 * cell_width,
                height * 0.75,
                cell_width,
                height * 0.25,
            ]
        }
    }
}

/// 一个窗格: 画面, 弹幕和按钮
fn pane_view(index: usize, pane: &Pane, [x, y, width, height]: [f32; 4]) -> El {
    let video = el()
        .key(format!("video-{index}"))
        .absolute(0.0, 0.0)
        .size(width, height)
        .native_surface(pane.player.surface(), SurfaceFit::Fit)
        .on_layout_tx(move |monitor: &mut Monitor, area, tx| {
            tx.live_only();
            if let Some(pane) = monitor.panes.get(index) {
                let scale = tx.scale();
                pane.player
                    .set_size(to_pixels(area[2] * scale), to_pixels(area[3] * scale));
            }
        });
    let danmaku = (0..DANMAKU_PER_PANE).map(|line| danmaku_view(index, line, width));
    let state = if pane.is_playing {
        "播放中"
    } else {
        "连接中"
    };
    let label = format!("{index} {state} · 点击 {}", pane.clicks);
    let clicker = button(&format!("click-{index}"), label, move |monitor| {
        if let Some(pane) = monitor.panes.get_mut(index) {
            pane.clicks += 1;
        }
    });

    el().key(format!("pane-{index}"))
        .absolute(x, y)
        .size(width, height)
        .clip_soft(0.0)
        .child(video)
        .children(danmaku)
        .child(clicker.absolute(8.0, height - 40.0))
}

/// 一行不停滚动的文字, 每行速度不同
fn danmaku_view(pane: usize, line: u8, width: f32) -> El {
    let period = 5.0 + f64::from(line) * 0.7;
    let slide = LoopSpec::slide(period, [1.0, 0.0], [-1.0, 0.0]).easing(Easing::LINEAR);

    row()
        .key(format!("danmaku-{pane}-{line}"))
        .absolute(0.0, 8.0 + f32::from(line) * DANMAKU_LINE_HEIGHT)
        .w(width)
        .looping(slide)
        .child(text(format!("第 {line} 行弹幕，测试滚动是否流畅")).color(Color::WHITE))
}

/// 带文字的按钮
fn button(key: &str, label: String, action: impl Fn(&mut Monitor) + 'static) -> El {
    col()
        .key(key.to_owned())
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(Color::BLACK.alpha(0.7))
        .on_press(action)
        .child(text(label).color(Color::WHITE))
}

/// 转成像素, 至少为 1
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "窗格大小是不大的正数"
)]
fn to_pixels(length: f32) -> u32 {
    length.round().max(1.0) as u32
}

/// 加上 B 站要求的请求头
fn source(url: &str) -> Source {
    let headers = [
        ("Referer", "https://live.bilibili.com/"),
        ("User-Agent", USER_AGENT),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned()));

    Source {
        url: url.to_owned(),
        headers: headers.into(),
    }
}
