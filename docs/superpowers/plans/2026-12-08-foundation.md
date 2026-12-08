# 基础 crate 开发计划

**目标：** 把界面之外的能力和通用组件做成可独立测试的 crate，并验证 12 路直播能显示在 Rune 窗口里。

**设计：** `docs/superpowers/specs/2026-12-08-rust-client-design.md`

**规范：** 根目录 `AGENTS.md`，每个任务都要遵守。

## 进行方式

任务 1–7 互不依赖，各自在独立的 worktree 和分支里并行。每个任务只改自己的 crate 目录，以及根 `Cargo.toml` 的 `[workspace.dependencies]` 和 `Cargo.lock`。

任务 7 已经完成，画面方案可行。其余任务全部合并后，再写第二份计划：主窗口、窗格页、账号、调音台、独立窗口。

每个任务的步骤相同：按“必须有的测试”先写会失败的测试，再实现，跑完 `AGENTS.md` 里的检查（可只跑自己的 crate），最后提交。下面的公开接口是和其他部分的约定，名字和类型不要改；觉得不合理就在交付说明里写出来。私有实现和额外的小方法自行决定。

## 依赖版本

用到时才加进根 `Cargo.toml`（cargo 会对没用到的依赖告警），统一用下面的版本：

```toml
brotli = "9"
flate2 = "1"
libloading = "0.8"
md-5 = "0.10"
pinyin = "0.11"
reqwest = { version = "0.13", default-features = false, features = ["json", "query", "form", "rustls"] }
rusqlite = { version = "*", features = ["bundled"] }   # 用 cargo add 查到的最新版，写成具体版本
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tempfile = "3"
thiserror = "2"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "sync", "time"] }
tokio-tungstenite = { version = "0.30", features = ["rustls-tls-webpki-roots"] }
windows = "0.62"
```

## 容易漏掉的情况

1. 保存的布局文件被改坏，读出重叠或越界的窗格：必须拒绝，不能崩溃。→ 任务 1
2. 弹幕服务器发来截断、超长或压缩后极大的包：返回错误，内存不失控。→ 任务 4
3. 保存时断电：旧数据还在，数据库能正常打开。→ 任务 5
4. 输入法正在选字时按 Enter 或 Esc：只影响选字，不触发发送或关闭。→ 任务 6
5. 播放中显卡驱动重置或 Rune 重建显卡设备：画面能重新接上。→ 任务 7

---

## 任务 1：`blm-layout`

参考草稿 `docs/superpowers/specs/2026-12-08-mockup.html` 里的 `split`、`growPlan`、`grow`、`remove`、`fillDir`、`side`、`tidy`、`merge`、`largest`，行为一致。

```rust
pub const MAX_PANES: usize = 12;

pub struct PaneId(/* u32 */);              // Copy + Eq + Hash + serde
pub enum Side { Left, Right, Up, Down }
pub enum Axis { Horizontal, Vertical }      // Horizontal 表示调整列宽
pub enum Preset { One, Four, Six, Nine, Twelve, OneLargeFive, OneLargeSeven, TwoLargeFour }

pub struct Area { pub column: u16, pub row: u16, pub column_span: u16, pub row_span: u16 }
pub struct Rect { pub x: f32, pub y: f32, pub width: f32, pub height: f32 } // 占整个区域的比例，0..=1
pub struct Pane { /* id(), area() */ }

impl Layout {                                // Clone + PartialEq + serde
    pub fn preset(preset: Preset) -> Self;
    pub fn panes(&self) -> &[Pane];
    pub fn rect(&self, pane: PaneId) -> Option<Rect>;
    pub fn split(&mut self, pane: PaneId, side: Side) -> Result<PaneId, LayoutError>;
    /// 返回被占用而删除的空窗格。
    pub fn grow(&mut self, pane: PaneId, side: Side, is_empty: impl Fn(PaneId) -> bool) -> Result<Vec<PaneId>, LayoutError>;
    pub fn can_grow(&self, pane: PaneId, side: Side, is_empty: impl Fn(PaneId) -> bool) -> bool;
    pub fn remove(&mut self, pane: PaneId) -> Result<(), LayoutError>;
    pub fn can_remove(&self, pane: PaneId) -> bool;
    /// 移动第 `index` 条内部分隔线，`delta` 是占整个区域的比例。每条轨道保留最小尺寸。
    pub fn move_divider(&mut self, axis: Axis, index: usize, delta: f32) -> Result<(), LayoutError>;
    /// 按实际像素比例找面积最大的窗格，以及应该往哪边切。
    pub fn largest(&self, width: f32, height: f32) -> Option<(PaneId, Side)>;
}

pub enum LayoutError { Full, UnknownPane, Blocked, LastPane, UnknownDivider, Invalid }
```

布局不保存窗格里放了什么。交换内容由调用方完成，`PaneId` 不变。反序列化必须校验：无重叠、无空隙、不越界、轨道尺寸为正的有限数、数量 1..=12、id 不重复。

必须有的测试：
- 每个预设的数量正确，并且铺满不重叠。
- 满 12 个时 `split` 返回 `Full`，布局不变。
- 四个方向切分后，新窗格在对应一侧，原窗格 id 不变。
- `grow` 遇到有内容的窗格返回 `Blocked`，布局不变。
- `remove` 最后一个返回 `LastPane`；删除后由相邻窗格补满。
- `move_divider` 不会让轨道小于最小尺寸；`NaN` 和无穷大返回 `Invalid`。
- 用固定种子做至少 5000 次随机操作，每次都铺满、不重叠、不超过 12 个，没删的 id 都还在。
- 序列化往返相等；重叠、留缝、越界的 JSON 都被拒绝。

## 任务 2：`blm-search`

```rust
pub struct Document {
    /// 靠前的字段同级时优先，例如主播名、别名、标题、分组名。
    pub texts: Vec<String>,
    /// 房间号、短号、BV 号。
    pub identifiers: Vec<String>,
    pub is_live: bool,
}

impl<K> Index<K> {
    pub fn new() -> Self;
    pub fn insert(&mut self, key: K, document: Document);
    pub fn clear(&mut self);
    /// 空查询返回全部：直播中的在前，其余保持插入顺序。
    pub fn search(&self, query: &str) -> Vec<&K>;
}

pub enum Target { Room(u64), Video(String) }
/// 识别房间号、直播间链接、BV 号和视频链接。不是时返回 `None`。
pub fn parse_target(input: &str) -> Option<Target>;
```

拼音在 `insert` 时算好，`search` 不重复转换。用 `pinyin` crate 的多音字功能。排序规则见设计 4.2。查询里有直播间或视频链接时，按其中的号码匹配。

必须有的测试：
- “猫咖日常”能被 `maokarichang`、`mkrc`、`maokrc`、`猫krc`、`MKRC`、`咖日` 搜到，不能被 `mkrx` 搜到。
- 多音字：“音乐电台”用 `yinyue` 和 `yinle` 都能搜到。
- 空格分开的词要全部匹配，可以分别命中不同字段。
- 排序：号码完全一致、文字开头、文字包含、拼音，同级直播中的在前。
- 短号和房间号都能命中同一个条目，结果不重复。
- `parse_target`：纯数字、`https://live.bilibili.com/5520?x=1`、`live.bilibili.com/h5/5520`、`BV1xx411c7mD`、视频链接；大小写不同的 BV 前缀；其他网站返回 `None`，例如 `https://evil.com/live.bilibili.com/5520`。
- 全角空格、表情、空字符串不崩溃。
- 2000 条数据搜索一次，在 release 下不超过 5 ms（写成 `examples/`，不写成测试）。

## 任务 3：`blm-danmaku`

```rust
pub struct TrackOptions {
    pub width: f32, pub height: f32,   // 像素
    pub rows: u8,                      // 1..=10
    pub font_size: f32,                // 12..=36
    pub duration: Duration,            // 从右侧出现到完全离开左侧
}

pub struct Placement { pub row: u8, pub top: f32 }

impl<T> Track<T> {
    pub fn new(options: TrackOptions) -> Self;
    /// 没有不重叠的位置时返回 `None`，这条弹幕丢弃。
    pub fn push(&mut self, now: Duration, text_width: f32, item: T) -> Option<Placement>;
    /// 清掉已离开的，返回仍可见的内容和左边缘位置。
    pub fn visible(&mut self, now: Duration) -> impl Iterator<Item = VisibleItem<'_, T>>;
    /// 窗格大小、行数或字号改变时调用，已有弹幕保留，放不下的行移除。
    pub fn resize(&mut self, options: TrackOptions);
    pub fn clear(&mut self);
    pub fn is_empty(&self) -> bool;
}

pub struct VisibleItem<'a, T> { pub item: &'a T, pub left: f32, pub top: f32 }
```

时间由调用方传入，内部不取系统时间。行高和草稿一致：`字号 × 1.4 + 5`，第一行距顶部 10。窗格高度放不下的行不使用。

必须有的测试：
- 同一行前后两条在整个过程中都不重叠，包括后一条更长、速度更快时。
- 行满时返回 `None`，前一条走远后同一行可再用。
- 高度只够两行时，`rows = 10` 也只用两行；一行都放不下时返回 `None`。
- `resize` 变窄变矮后没有越界的行；宽度为 0 不崩溃。
- 时间倒退（系统休眠）不崩溃，不产生 `NaN`。

## 任务 4：`blm-api`

参考 blm2 仓库的 `src/main/modules/bili-api/`（只看接口地址和字段）和 bilibili-API-collect。

```rust
pub struct Credential { /* cookie 字符串；Debug 隐藏内容 */ }
impl Credential {
    /// 缺少 SESSDATA、bili_jct 或 DedeUserID 时返回错误。
    pub fn parse(cookie: &str) -> Result<Self, ApiError>;
    pub fn user_id(&self) -> u64;
}

#[derive(Clone)]
pub struct Client { /* 内部共享连接池 */ }
impl Client {
    pub fn new(credential: Option<Credential>) -> Result<Self, ApiError>;
    pub async fn me(&self) -> Result<Account, ApiError>;                      // id、名字、头像
    pub async fn room(&self, id: u64) -> Result<Room, ApiError>;              // 支持短号，返回真实房间号、主播信息、封面
    pub async fn live_statuses(&self, user_ids: &[u64]) -> Result<Vec<Room>, ApiError>;
    pub async fn followed_live_rooms(&self) -> Result<Vec<Room>, ApiError>;   // 只要正在开播的，自动翻页
    pub async fn streams(&self, room_id: u64, quality: Option<Quality>) -> Result<Streams, ApiError>;
    pub async fn emoticons(&self, room_id: u64) -> Result<Vec<EmoticonPackage>, ApiError>;
    pub async fn danmaku_limit(&self, room_id: u64) -> Result<usize, ApiError>;
    pub async fn send_danmaku(&self, room_id: u64, message: &Message) -> Result<(), ApiError>;
    pub async fn connect(&self, room_id: u64) -> Result<LiveConnection, ApiError>;
}

pub struct Quality(pub u32);
pub struct QualityOption { pub quality: Quality, pub name: String }
pub struct Streams { pub current: Quality, pub options: Vec<QualityOption>, pub urls: Vec<String> } // 按推荐顺序
pub enum Message { Text(String), Emoticon { id: String } }

impl LiveConnection { pub async fn next(&mut self) -> Option<Result<LiveEvent, ApiError>>; }
pub enum LiveEvent {
    Danmaku(Danmaku),      // 文字、颜色、可选表情图片、是否自己发的
    LiveStarted, LiveEnded,
    RoomChanged { title: String },
}

pub enum ApiError { /* Network、Decode、Rejected { code, message }、NotLoggedIn、InvalidCredential、Protocol */ }
```

- `reqwest` + `tokio`，TLS 用 rustls。调用方提供 tokio 运行时。
- 需要 WBI 签名的接口要签名，密钥按天缓存。未登录也要能取流和收弹幕。
- 超时 10 秒。重试和重连由调用方决定，这里不做。
- 带 cookie 的客户端不能把 cookie 带到 B 站以外的域名，包括重定向之后。
- 弹幕包支持无压缩、zlib、brotli，解压后上限 8 MiB，包里可嵌套多条。未知的 `cmd` 忽略。
- 丢弃 `LiveConnection` 时连接和心跳都停止。

必须有的测试（响应样例手写，去掉个人信息，放在 `tests/fixtures/`）：
- 每个接口的解析，包括 `code != 0` 变成 `Rejected` 并保留原因。
- WBI 签名用公开文档里的例子核对。
- `Credential` 的 `Debug` 输出不含任何 cookie 值。
- 弹幕包：三种压缩、一包多条、长度字段小于头部、截断、声明长度超大、解压超过上限。
- 未知 `cmd` 和缺字段的弹幕不会中断连接。

另外写 `examples/room.rs`：输入房间号，打印信息、清晰度，收 30 秒弹幕。只读，不发送。

## 任务 5：`blm-store`

```rust
#[derive(Clone)]
pub struct Store { /* 数据目录 */ }
impl Store {
    pub fn open(directory: impl Into<PathBuf>) -> Result<Self, StoreError>;
    /// 没有保存过时返回 `None`。
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, StoreError>;
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StoreError>;
    pub fn remove(&self, name: &str) -> Result<(), StoreError>;

    pub fn save_secret(&self, name: &str, secret: &[u8]) -> Result<(), StoreError>;
    pub fn load_secret(&self, name: &str) -> Result<Option<Secret>, StoreError>;
    pub fn remove_secret(&self, name: &str) -> Result<(), StoreError>;
}

pub struct Secret(/* 私有 */);   // AsRef<[u8]>，Debug 隐藏内容
pub enum StoreError { /* InvalidName、Io、Database、Encode、Decode、Corrupted { backup: PathBuf }、NewerVersion、Crypto */ }
```

- 数据存在 `directory` 下的 SQLite 文件 `blm.db`，用 `rusqlite` 的 `bundled` 功能，不依赖系统安装。程序传入的目录是 `%APPDATA%\\blm`，目录不存在时创建；`blm-store` 自己不决定目录。
- 两张表：`documents(name TEXT PRIMARY KEY, value TEXT NOT NULL)` 存 JSON，`secrets(name TEXT PRIMARY KEY, value BLOB NOT NULL)` 存密文。以后的播放列表等再加自己的表。
- 用 `PRAGMA user_version` 记录结构版本，打开时在一个事务里逐级升级。文件版本比程序新时返回 `NewerVersion`，不改动文件。
- 开启 WAL、`synchronous = FULL`、`secure_delete = ON`，忙等待 5 秒。`remove_secret` 之后执行 `wal_checkpoint(TRUNCATE)`，让旧密文不留在文件里。
- `Store` 可以克隆，克隆之间共用一个加锁的连接。所有语句用参数绑定，不拼接。
- `name` 只允许小写字母、数字和 `-`，长度 1..=64。
- 数据库文件损坏时，把 `blm.db` 连同 `-wal`、`-shm` 改名为备份再返回 `Corrupted`，下次打开从空数据开始，多次损坏的备份不互相覆盖。只在 SQLite 报告“不是数据库”或“已损坏”时这样做，文件被占用、磁盘满等错误不能改名。
- 单条 JSON 解析失败时返回 `Decode`，保留原数据，不影响其他条目。
- 加密用 Windows DPAPI 当前用户范围，`windows` crate。其他平台编译通过，但返回 `Crypto` 错误。
- 同一进程内多线程同时保存同一个名字，结果是其中一份完整数据。

必须有的测试：读写往返、重新打开后数据还在、不存在返回 `None`、非法名字（`../x`、空、大写）、名字里有引号时被拒绝、损坏文件备份两次、文件被占用时不改名、版本比程序新时拒绝、单条解析失败不影响其他条目、多线程并发保存、未提交的事务不生效、数据库文件里找不到明文、篡改密文返回错误、删除后文件里找不到旧密文、`Secret` 的 `Debug` 不含内容。

## 任务 6：`blm-ui`

深色主题和尺寸取自草稿。图标用草稿 `P` 对象里的 SVG 路径，存成 `assets/icons/*.svg` 并编进程序。

组件是返回 `rune::El` 的函数或小的构建器，状态由调用方保存，事件用 `fn` 或闭包改调用方的状态 `S`。

| 组件 | 要求 |
|---|---|
| `Theme` | 颜色、圆角、字号、动画参数，作为普通数据传入 |
| `icon`、`icon_button`、`button`、`avatar` | 有选中、禁用、危险状态；头像没有图时显示首字 |
| `slider` | 横向和纵向，支持拖动、滚轮、方向键 |
| `menu` | 普通项、分隔线、一行四个方向箭头 |
| `popover` | 自动避开窗口边缘，点外面或 Esc 关闭 |
| `modal` | 遮罩、Esc、点外面关闭 |
| `text_input` | 单行，包装 Rune 的文本编辑，加上占位、字数上限和禁用 |

- 先看 Rune 自带的输入、弹层、焦点和弹簧能做到什么，只补缺的部分。参考 `crates/rune/README.md` 和 `examples/`，不依赖 rune-kit。
- 输入法正在选字时，Enter 和 Esc 不触发发送或关闭。
- 字数上限按用户看到的字数计算，粘贴超长时截断，不切开表情；粘贴的换行变成空格。
- 所有可点的组件能用 Tab 聚焦，用 Enter 或空格触发，焦点样式只在键盘操作时显示。
- `examples/gallery.rs` 展示全部组件和各种状态，能用 `--snap` 截图。

必须有的测试（用 `rune::Runtime`）：滑条的范围和步进、输入框的上限、粘贴换行、选字状态下的 Enter 和 Esc、弹层靠近四边时的位置、模态框 Esc 只关闭最上层。

## 任务 7：`blm-player` 和 12 路验证（已完成）

```rust
pub struct PlayerOptions { pub is_muted: bool, pub volume: u8 }
pub struct Source { pub url: String, pub headers: Vec<(String, String)> }

impl Player {                                // 每个窗格一个，丢弃后在后台释放
    /// 有新画面或新事件时调用 `waker`。启动失败通过事件通知，不阻塞界面。
    pub fn new(options: PlayerOptions, waker: rune::Waker) -> Result<Self, PlayerError>;
    pub fn load(&self, source: Source);
    pub fn stop(&self);
    pub fn set_paused(&self, is_paused: bool);
    pub fn set_volume(&self, volume: u8);    // 0..=100
    pub fn set_muted(&self, is_muted: bool);
    pub fn set_size(&self, width: u32, height: u32); // 物理像素
    pub fn next_event(&self) -> Option<PlayerEvent>;
    pub fn surface(&self) -> &rune::NativeSurface;
    pub fn stats(&self) -> PlayerStats;
}
pub enum PlayerEvent { Started, Buffering(bool), VideoSize { width: u32, height: u32 }, Ended(EndReason) }
pub enum EndReason { Finished, Failed(PlayerError), Crashed(PlayerError) } // Crashed 需要重新创建播放器
```

- 运行时从程序目录或 `vendor/mpv/` 加载 `libmpv-2.dll`，用 `libloading`，不链接导入库。找不到时返回说明清楚的错误。
- 已实现，见 `crates/blm-player`。压力测试：`cargo run -p blm-player --example many_streams -- <地址>... --cycle`。
- D3D11 不可用时返回错误，不退回软件渲染，12 路软件渲染不可用。

通过标准见设计第 8 节。不通过就停下来报告，不换方案硬做。
