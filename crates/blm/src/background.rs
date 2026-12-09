//! 后台任务和它们送回界面线程的消息。

use std::future::Future;
use std::sync::mpsc;

use anyhow::Context;
use blm_api::{ApiError, Client, Room};
use rune::Waker;
use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

use crate::live::{LiveId, LiveMessage};

/// 请求都在等网络，两个线程足够。
const WORKER_THREADS: usize = 2;

/// 后台任务的结果，由界面线程在 `poll` 里处理。
pub(crate) enum Message {
    Live(LiveId, LiveMessage),

    /// 图片地址和下载结果。
    Picture(String, Result<Vec<u8>, ApiError>),

    /// 添加过的直播间的最新信息。
    Rooms(Result<Vec<Room>, ApiError>),
}

/// 各个直播共用的接口和后台任务。
pub(crate) struct Services {
    pub(crate) client: Client,
    pub(crate) background: Background,
}

impl Services {
    pub(crate) fn new(waker: Waker) -> anyhow::Result<Self> {
        Ok(Self {
            client: Client::new(None).context("创建网络客户端失败")?,
            background: Background::new(waker).context("启动后台线程失败")?,
        })
    }
}

/// 运行后台任务，并收集它们的消息。
pub(crate) struct Background {
    /// 只在丢弃时取走。
    runtime: Option<Runtime>,
    outbox: Outbox,
    inbox: mpsc::Receiver<Message>,
}

impl Background {
    pub(crate) fn new(waker: Waker) -> std::io::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(WORKER_THREADS)
            .thread_name("blm-background")
            .enable_all()
            .build()?;
        let (sender, inbox) = mpsc::channel();

        Ok(Self {
            runtime: Some(runtime),
            outbox: Outbox { sender, waker },
            inbox,
        })
    }

    /// 启动任务，丢弃返回值时任务停止。
    pub(crate) fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) -> Task {
        Task(self.runtime.as_ref().map(|runtime| runtime.spawn(future)))
    }

    pub(crate) fn outbox(&self) -> Outbox {
        self.outbox.clone()
    }

    pub(crate) fn waker(&self) -> Waker {
        self.outbox.waker.clone()
    }

    pub(crate) fn next_message(&self) -> Option<Message> {
        self.inbox.try_recv().ok()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        // 默认会等任务结束，关闭窗口时不应该等网络
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// 后台任务用它把消息送回界面线程。
#[derive(Clone)]
pub(crate) struct Outbox {
    sender: mpsc::Sender<Message>,
    waker: Waker,
}

impl Outbox {
    pub(crate) fn send(&self, message: Message) {
        // 接收端只在程序退出时关闭，这时消息已经没有用了
        if self.sender.send(message).is_ok() {
            (self.waker)();
        }
    }
}

/// 正在运行的后台任务，丢弃时停止。
pub(crate) struct Task(Option<JoinHandle<()>>);

impl Drop for Task {
    fn drop(&mut self) {
        if let Some(handle) = &self.0 {
            handle.abort();
        }
    }
}
