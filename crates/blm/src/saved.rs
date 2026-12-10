use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use anyhow::Context;
use blm_api::{Credential, Room};
use blm_layout::{Layout, PaneId};
use blm_store::{Store, StoreError};
use rune::WindowPlacement;
use serde::{Deserialize, Serialize};

use crate::accounts::{AccountId, SavedAccounts};
use crate::live::{LiveSettings, MasterVolume};

/// 保存 [`Session`] 的名字
const SESSION: &str = "session";

/// 保存 [`SavedRoom`] 列表的名字
const ROOMS: &str = "rooms";

/// 保存 [`SavedAccounts`] 的名字
const ACCOUNTS: &str = "accounts";

/// 放各个账号网页数据的目录名
const WEBVIEWS: &str = "webview";

/// 所有要保存的数据
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Saved {
    /// 窗口和窗格
    pub(crate) session: Session,

    /// 添加过的直播间, 按添加的先后排列
    pub(crate) rooms: Vec<SavedRoom>,

    /// 登录过的账号, 不含 cookie
    pub(crate) accounts: SavedAccounts,
}

/// 启动时读出来的数据
pub(crate) struct Loaded {
    /// 所有要保存的数据
    pub(crate) saved: Saved,

    /// 解密出来的登录信息, 读不出来的账号没有
    pub(crate) credentials: Vec<(AccountId, Credential)>,

    /// 之后用来保存的线程
    pub(crate) saver: Saver,
}

/// 窗口, 布局和每个窗格的内容
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Session {
    /// 窗口的位置, 第一次打开时为空
    pub(crate) window: Option<SavedWindow>,

    /// 窗口是否置顶
    pub(crate) is_on_top: bool,

    /// 总音量
    pub(crate) master: MasterVolume,

    /// 窗格的排列, 第一次打开时为空
    pub(crate) layout: Option<Layout>,

    /// 窗格和里面的房间号
    pub(crate) panes: Vec<(PaneId, u64)>,

    /// 换到更小的布局时放不下的直播间
    pub(crate) parked: Vec<u64>,

    /// 自己保存的布局
    pub(crate) layouts: Vec<SavedLayout>,
}

/// 自己保存的一种布局
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedLayout {
    /// 保存时分配, 删掉别的布局后也不变
    pub(crate) id: u32,

    /// 窗格的排列
    pub(crate) layout: Layout,
}

/// 添加过的直播间和它的设置
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedRoom {
    /// 上次获取到的直播间信息
    pub(crate) room: Room,

    /// 播放这个直播间时使用的设置
    #[serde(default)]
    pub(crate) settings: LiveSettings,
}

/// 窗口的位置和大小, 单位是物理像素
///
/// 最大化时是还原后的位置和大小
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedWindow {
    /// 左上角在桌面上的位置
    position: (i32, i32),

    /// 内容区域的大小
    size: (u32, u32),

    /// 当时显示器的缩放比例
    scale: f64,

    /// 是否最大化
    is_maximized: bool,
}

impl SavedWindow {
    /// 最小化时没有有效的大小, 返回 `None`
    pub(crate) fn new(placement: &WindowPlacement) -> Option<Self> {
        let (position, size) = placement
            .restore
            .unwrap_or((placement.position, placement.content_size));
        if placement.minimized || size.0 == 0 || size.1 == 0 {
            return None;
        }

        Some(Self {
            position,
            size,
            scale: placement.scale,
            is_maximized: placement.maximized,
        })
    }

    /// 转成 Rune 打开窗口时使用的位置
    pub(crate) fn placement(self) -> WindowPlacement {
        WindowPlacement {
            position: self.position,
            content_size: self.size,
            scale: self.scale,
            maximized: self.is_maximized,
            ..WindowPlacement::default()
        }
    }
}

/// 读取保存的数据和登录信息, 并启动之后用来保存的线程
///
/// 会访问磁盘, 只在窗口打开之前调用
pub(crate) fn load() -> anyhow::Result<Loaded> {
    let store = open()?;
    let saved = read(&store)?;
    let credentials = read_credentials(&store, &saved.accounts);
    let webviews = data_directory()?.join(WEBVIEWS);
    if let Err(error) = remove_unused_webviews(&webviews, &saved.accounts) {
        tracing::warn!("清理没用的网页数据失败：{error:#}");
    }
    let saver = Saver::start(store, saved.clone())?;

    Ok(Loaded {
        saved,
        credentials,
        saver,
    })
}

/// 账号登录网页用的数据目录, 每个账号一个
pub(crate) fn webview_directory(id: AccountId) -> anyhow::Result<PathBuf> {
    Ok(data_directory()?.join(WEBVIEWS).join(id.0.to_string()))
}

/// 删除不属于任何账号的网页数据
///
/// 登录到一半退出程序时, 预留的编号没有用上, 它的网页数据会留下来
fn remove_unused_webviews(directory: &Path, accounts: &SavedAccounts) -> anyhow::Result<()> {
    let entries = match fs::read_dir(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result.context("读取网页数据目录失败")?,
    };

    for entry in entries {
        let entry = entry.context("读取网页数据目录失败")?;
        let id = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok());
        let is_used = accounts
            .accounts
            .iter()
            .any(|account| Some(account.id.0) == id);
        if !is_used {
            fs::remove_dir_all(entry.path()).context("删除网页数据失败")?;
        }
    }

    Ok(())
}

/// 用户数据目录里本程序的目录
/// 用户数据目录, 数据库, 网页数据和日志都放在这里
pub(crate) fn data_directory() -> anyhow::Result<PathBuf> {
    let directory = std::env::var_os("APPDATA").context("找不到用户数据目录")?;

    Ok(PathBuf::from(directory).join("blm"))
}

/// 保存账号 cookie 的密文名字
fn cookie_name(id: AccountId) -> String {
    format!("cookie-{}", id.0)
}

/// 打开用户数据目录里的数据库
fn open() -> anyhow::Result<Store> {
    let directory = data_directory()?;

    match Store::open(&directory) {
        // 损坏的文件已经改名备份, 再打开一次就是空的
        Err(StoreError::Corrupted { backup }) => {
            tracing::error!("数据库损坏，已备份到 {}", backup.display());
            Store::open(directory)
        }
        result => result,
    }
    .context("打开数据库失败")
}

/// 读取保存的数据, 没有保存过时使用默认值
fn read(store: &Store) -> anyhow::Result<Saved> {
    let session = match store.load(SESSION) {
        // 只丢失窗格的排列, 不值得因此停止保存
        Err(StoreError::Decode(error)) => {
            tracing::warn!("窗格数据无效，使用默认布局：{error}");
            None
        }
        result => result.context("读取窗格失败")?,
    };
    let rooms = store.load(ROOMS).context("读取直播间失败")?;
    let accounts = store.load(ACCOUNTS).context("读取账号失败")?;

    Ok(Saved {
        session: session.unwrap_or_default(),
        rooms: rooms.unwrap_or_default(),
        accounts: accounts.unwrap_or_default(),
    })
}

/// 解密每个账号的 cookie
///
/// 读不出来的跳过, 这些账号会标成需要重新登录
fn read_credentials(store: &Store, accounts: &SavedAccounts) -> Vec<(AccountId, Credential)> {
    let read = |id| -> anyhow::Result<Option<Credential>> {
        let Some(secret) = store.load_secret(&cookie_name(id))? else {
            return Ok(None);
        };
        let cookie = std::str::from_utf8(secret.as_ref()).context("cookie 不是文字")?;

        Ok(Some(Credential::parse(cookie)?))
    };

    accounts
        .accounts
        .iter()
        .filter_map(|account| match read(account.id) {
            Ok(credential) => credential.map(|credential| (account.id, credential)),
            Err(error) => {
                tracing::warn!("读取账号 {} 的登录信息失败：{error:#}", account.id.0);
                None
            }
        })
        .collect()
}

/// 在后台线程里保存数据
pub(crate) struct Saver {
    /// 最近一次交给后台线程的数据
    last: Saved,

    /// 发给后台线程的任务
    sender: mpsc::Sender<Job>,
}

/// 后台线程的任务
enum Job {
    /// 保存数据
    Save(Box<Saved>),

    /// 加密保存账号的 cookie
    SaveCookie(AccountId, String),

    /// 删除账号的 cookie 和网页数据
    Forget(AccountId),

    /// 前面的都写完后回复
    Flush(mpsc::Sender<()>),
}

impl Saver {
    /// 启动保存线程, `last` 是数据库里现有的数据
    fn start(store: Store, last: Saved) -> anyhow::Result<Self> {
        let (sender, jobs) = mpsc::channel();
        let written = last.clone();
        thread::Builder::new()
            .name("blm-saver".to_owned())
            .spawn(move || run(&store, written, jobs))
            .context("启动保存线程失败")?;

        Ok(Self { last, sender })
    }

    /// 和上次相同时什么也不做
    pub(crate) fn save(&mut self, saved: Saved) {
        if saved == self.last {
            return;
        }

        self.last = saved.clone();
        self.send(Job::Save(Box::new(saved)));
    }

    /// 在后台加密保存账号的 cookie
    pub(crate) fn save_cookie(&self, id: AccountId, cookie: String) {
        self.send(Job::SaveCookie(id, cookie));
    }

    /// 在后台删除账号的 cookie 和网页数据
    pub(crate) fn forget(&self, id: AccountId) {
        self.send(Job::Forget(id));
    }

    /// 交给后台线程
    fn send(&self, job: Job) {
        if self.sender.send(job).is_err() {
            tracing::error!("保存线程已经停止");
        }
    }

    /// 等待之前的数据写完
    pub(crate) fn flush(&self) {
        let (sender, done) = mpsc::channel();

        if self.sender.send(Job::Flush(sender)).is_err() || done.recv().is_err() {
            tracing::error!("保存线程已经停止");
        }
    }
}

/// 依次执行任务, 直到 [`Saver`] 被丢弃
fn run(store: &Store, mut written: Saved, jobs: mpsc::Receiver<Job>) {
    for job in jobs {
        match job {
            Job::Save(saved) => match write(store, &written, &saved) {
                Ok(()) => written = *saved,
                Err(error) => tracing::error!("保存数据失败：{error}"),
            },
            Job::SaveCookie(id, cookie) => {
                if let Err(error) = store.save_secret(&cookie_name(id), cookie.as_bytes()) {
                    tracing::error!("保存账号 {} 的登录信息失败：{error}", id.0);
                }
            }
            Job::Forget(id) => {
                if let Err(error) = forget(store, id) {
                    tracing::error!("删除账号 {} 的登录信息失败：{error:#}", id.0);
                }
            }
            // 对方不再等待时不需要回复
            Job::Flush(done) => drop(done.send(())),
        }
    }
}

/// 只写有变化的部分
fn write(store: &Store, written: &Saved, saved: &Saved) -> Result<(), StoreError> {
    if written.session != saved.session {
        store.save(SESSION, &saved.session)?;
    }
    if written.rooms != saved.rooms {
        store.save(ROOMS, &saved.rooms)?;
    }
    if written.accounts != saved.accounts {
        store.save(ACCOUNTS, &saved.accounts)?;
    }

    Ok(())
}

/// 删除账号的 cookie 和网页数据
fn forget(store: &Store, id: AccountId) -> anyhow::Result<()> {
    store.remove_secret(&cookie_name(id))?;

    match fs::remove_dir_all(webview_directory(id)?) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result.context("删除网页数据失败"),
    }
}

#[cfg(test)]
mod tests {
    use blm_layout::Preset;

    use super::*;
    use crate::accounts::SavedAccount;
    use crate::library::tests::room;

    /// 等待写完后, 从数据库读回的内容和保存的一样
    #[test]
    fn saved_data_is_read_back_after_flushing() {
        let directory = std::env::temp_dir().join(format!("blm-saved-{}", std::process::id()));
        let layout = Layout::preset(Preset::OneLargeFive);
        let pane = layout.panes()[0].id();
        let saved = Saved {
            session: Session {
                layout: Some(layout),
                panes: vec![(pane, 1)],
                parked: vec![2],
                ..Session::default()
            },
            rooms: vec![SavedRoom {
                room: room(1, "甲"),
                settings: LiveSettings::default(),
            }],
            accounts: SavedAccounts::default(),
        };

        let store = Store::open(&directory).unwrap();
        let mut saver = Saver::start(store.clone(), Saved::default()).unwrap();
        saver.save(saved.clone());
        saver.flush();
        drop(saver);
        let loaded = read(&store).unwrap();
        drop(store);
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(loaded, saved);
    }

    /// 登录到一半退出时留下的网页数据在下次启动时删掉, 账号自己的保留
    #[test]
    fn unused_webviews_are_removed() {
        let directory = std::env::temp_dir().join(format!("blm-webviews-{}", std::process::id()));
        for name in ["0", "1"] {
            fs::create_dir_all(directory.join(name)).unwrap();
        }
        let accounts = SavedAccounts {
            accounts: vec![SavedAccount {
                id: AccountId(0),
                user_id: 1,
                name: "甲".to_owned(),
                avatar_url: String::new(),
            }],
            ..SavedAccounts::default()
        };

        remove_unused_webviews(&directory, &accounts).unwrap();
        let left: Vec<_> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(left, ["0"]);
    }

    /// 最小化时的大小没有意义, 不能覆盖之前的位置
    #[test]
    fn minimized_window_is_not_saved() {
        let placement = WindowPlacement {
            content_size: (1280, 720),
            minimized: true,
            ..WindowPlacement::default()
        };
        assert_eq!(SavedWindow::new(&placement), None);
    }

    /// 最大化时保存还原后的大小, 重新打开后还能还原
    #[test]
    fn maximized_window_keeps_its_restored_size() {
        let placement = WindowPlacement {
            content_size: (1920, 1080),
            restore: Some(((10, 20), (1280, 720))),
            maximized: true,
            scale: 1.0,
            ..WindowPlacement::default()
        };
        let restored = SavedWindow::new(&placement).unwrap().placement();
        assert_eq!(
            (restored.position, restored.content_size, restored.maximized),
            ((10, 20), (1280, 720), true)
        );
    }
}
