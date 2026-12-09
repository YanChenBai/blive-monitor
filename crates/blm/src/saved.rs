//! 重启后要恢复的数据，以及在单独的线程里保存它们。

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use anyhow::Context;
use blm_api::Room;
use blm_layout::{Layout, PaneId};
use blm_store::{Store, StoreError};
use rune::WindowPlacement;
use serde::{Deserialize, Serialize};

use crate::live::LiveSettings;

const SESSION: &str = "session";
const ROOMS: &str = "rooms";

/// 所有要保存的数据。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Saved {
    pub(crate) session: Session,
    pub(crate) rooms: Vec<SavedRoom>,
}

/// 窗口、布局和每个窗格的内容。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Session {
    pub(crate) window: Option<SavedWindow>,
    pub(crate) is_on_top: bool,
    pub(crate) layout: Option<Layout>,

    /// 窗格和里面的房间号。
    pub(crate) panes: Vec<(PaneId, u64)>,

    /// 换到更小的布局时放不下的直播间。
    pub(crate) parked: Vec<u64>,
}

/// 添加过的直播间和它的设置。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedRoom {
    pub(crate) room: Room,

    #[serde(default)]
    pub(crate) settings: LiveSettings,
}

/// 窗口的位置和大小，单位是物理像素。最大化时是还原后的位置和大小。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedWindow {
    position: (i32, i32),
    size: (u32, u32),
    scale: f64,
    is_maximized: bool,
}

impl SavedWindow {
    /// 最小化时没有有效的大小，返回 `None`。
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

/// 读取保存的数据，并返回之后用来保存的线程。会访问磁盘，只在窗口打开之前调用。
pub(crate) fn load() -> anyhow::Result<(Saved, Saver)> {
    let store = open()?;
    let saved = read(&store)?;
    let saver = Saver::start(store, saved.clone())?;

    Ok((saved, saver))
}

fn open() -> anyhow::Result<Store> {
    let directory = std::env::var_os("APPDATA").context("找不到用户数据目录")?;
    let directory = PathBuf::from(directory).join("blm");

    match Store::open(&directory) {
        // 损坏的文件已经改名备份，再打开一次就是空的
        Err(StoreError::Corrupted { backup }) => {
            tracing::error!("数据库损坏，已备份到 {}", backup.display());
            Store::open(directory)
        }
        result => result,
    }
    .context("打开数据库失败")
}

fn read(store: &Store) -> anyhow::Result<Saved> {
    let session = match store.load(SESSION) {
        // 只丢失窗格的排列，不值得因此停止保存
        Err(StoreError::Decode(error)) => {
            tracing::warn!("窗格数据无效，使用默认布局：{error}");
            None
        }
        result => result.context("读取窗格失败")?,
    };
    let rooms = store.load(ROOMS).context("读取直播间失败")?;

    Ok(Saved {
        session: session.unwrap_or_default(),
        rooms: rooms.unwrap_or_default(),
    })
}

/// 在后台线程里保存数据。
pub(crate) struct Saver {
    last: Saved,
    sender: mpsc::Sender<Job>,
}

enum Job {
    Save(Box<Saved>),

    /// 前面的都写完后回复。
    Flush(mpsc::Sender<()>),
}

impl Saver {
    fn start(store: Store, last: Saved) -> anyhow::Result<Self> {
        let (sender, jobs) = mpsc::channel();
        let written = last.clone();
        thread::Builder::new()
            .name("blm-saver".to_owned())
            .spawn(move || run(&store, written, jobs))
            .context("启动保存线程失败")?;

        Ok(Self { last, sender })
    }

    /// 和上次相同时什么也不做。
    pub(crate) fn save(&mut self, saved: Saved) {
        if saved == self.last {
            return;
        }

        self.last = saved.clone();
        if self.sender.send(Job::Save(Box::new(saved))).is_err() {
            tracing::error!("保存线程已经停止");
        }
    }

    /// 等待之前的数据写完。
    pub(crate) fn flush(&self) {
        let (sender, done) = mpsc::channel();

        if self.sender.send(Job::Flush(sender)).is_err() || done.recv().is_err() {
            tracing::error!("保存线程已经停止");
        }
    }
}

fn run(store: &Store, mut written: Saved, jobs: mpsc::Receiver<Job>) {
    for job in jobs {
        match job {
            Job::Save(saved) => match write(store, &written, &saved) {
                Ok(()) => written = *saved,
                Err(error) => tracing::error!("保存数据失败：{error}"),
            },
            // 对方不再等待时不需要回复
            Job::Flush(done) => drop(done.send(())),
        }
    }
}

/// 只写有变化的部分。
fn write(store: &Store, written: &Saved, saved: &Saved) -> Result<(), StoreError> {
    if written.session != saved.session {
        store.save(SESSION, &saved.session)?;
    }
    if written.rooms != saved.rooms {
        store.save(ROOMS, &saved.rooms)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use blm_layout::Preset;

    use super::*;
    use crate::library::tests::room;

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
        };

        let store = Store::open(&directory).unwrap();
        let mut saver = Saver::start(store.clone(), Saved::default()).unwrap();
        saver.save(saved.clone());
        saver.flush();
        drop(saver);
        let loaded = read(&store).unwrap();
        drop(store);
        std::fs::remove_dir_all(directory).unwrap();

        assert_eq!(loaded, saved);
    }

    #[test]
    fn minimized_window_is_not_saved() {
        let placement = WindowPlacement {
            content_size: (1280, 720),
            minimized: true,
            ..WindowPlacement::default()
        };
        assert_eq!(SavedWindow::new(&placement), None);
    }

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
