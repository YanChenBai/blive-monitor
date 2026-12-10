use std::future::Future;
use std::sync::mpsc;

use anyhow::Context;
use blm_api::{Account, ApiError, Client, Credential, EmoticonPackage, Message as Danmaku, Room};
use rune::Waker;
use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

use crate::accounts::AccountId;
use crate::live::{LiveId, LiveMessage};
use crate::main_window::LoginResult;

/// 请求都在等网络, 两个线程足够
const WORKER_THREADS: usize = 2;

/// 后台任务的结果, 由界面线程在 `poll` 里处理
pub(crate) enum Message {
    /// 某个直播的后台结果
    Live(LiveId, LiveMessage),

    /// 图片地址和下载结果
    Picture(String, Result<Vec<u8>, ApiError>),

    /// 添加过的直播间的最新信息
    Rooms(Result<Vec<Room>, ApiError>),

    /// 登录窗口关闭了, 附带登录前预留的账号编号
    Login(AccountId, LoginResult),

    /// 启动后检查一个账号的登录
    AccountChecked(AccountId, Result<Account, ApiError>),

    /// 真实房间号和弹幕字数上限
    DanmakuLimit(u64, Result<usize, ApiError>),

    /// 真实房间号, 发出的弹幕和发送结果
    DanmakuSent(u64, Danmaku, Result<(), ApiError>),

    /// 真实房间号和当前账号在那里能用的表情
    Emoticons(u64, Result<Vec<EmoticonPackage>, ApiError>),

    /// 本地存着的表情列表, 先拿来显示, 之后还会收到 [`Message::Emoticons`]
    CachedEmoticons(u64, Vec<EmoticonPackage>),
}

/// 各个直播共用的接口和后台任务
pub(crate) struct Services {
    /// B 站接口, 克隆的开销很小
    pub(crate) client: Client,

    /// 执行后台任务
    pub(crate) background: Background,
}

impl Services {
    /// 创建网络客户端和后台线程, `credential` 为空时以游客身份访问
    pub(crate) fn new(waker: Waker, credential: Option<Credential>) -> anyhow::Result<Self> {
        Ok(Self {
            client: Client::new(credential).context("创建网络客户端失败")?,
            background: Background::new(waker).context("启动后台线程失败")?,
        })
    }
}

/// 运行后台任务, 并收集它们的消息
pub(crate) struct Background {
    /// 只在丢弃时取走
    runtime: Option<Runtime>,

    /// 复制给每个任务的发送端
    outbox: Outbox,

    /// 等待界面线程处理的消息
    inbox: mpsc::Receiver<Message>,
}

impl Background {
    /// 启动后台线程, 有新消息时调用 `waker`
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

    /// 启动任务, 丢弃返回值时任务停止
    pub(crate) fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) -> Task {
        Task(self.runtime.as_ref().map(|runtime| runtime.spawn(future)))
    }

    /// 给后台任务使用的发送端
    pub(crate) fn outbox(&self) -> Outbox {
        self.outbox.clone()
    }

    /// 唤醒界面线程的函数
    pub(crate) fn waker(&self) -> Waker {
        self.outbox.waker.clone()
    }

    /// 取出下一条消息, 没有时立即返回 `None`
    pub(crate) fn next_message(&self) -> Option<Message> {
        self.inbox.try_recv().ok()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        // 默认会等任务结束, 关闭窗口时不应该等网络
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// 后台任务用它把消息送回界面线程
#[derive(Clone)]
pub(crate) struct Outbox {
    /// 消息的发送端
    sender: mpsc::Sender<Message>,

    /// 唤醒界面线程的函数
    waker: Waker,
}

impl Outbox {
    /// 发送消息并唤醒界面线程
    pub(crate) fn send(&self, message: Message) {
        // 接收端只在程序退出时关闭, 这时消息已经没有用了
        if self.sender.send(message).is_ok() {
            (self.waker)();
        }
    }
}

/// 正在运行的后台任务, 丢弃时停止
pub(crate) struct Task(Option<JoinHandle<()>>);

#[cfg(test)]
impl Task {
    /// 什么也不做的任务, 测试时不启动后台线程
    pub(crate) fn idle() -> Self {
        Self(None)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if let Some(handle) = &self.0 {
            handle.abort();
        }
    }
}
