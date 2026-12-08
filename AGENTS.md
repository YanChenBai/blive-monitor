# 开发规范

blive-monitor 是用 Rust + libmpv + [Rune](https://github.com/anomalyco/rune) 写的 B 站客户端。动手前先读：

- 设计：`docs/superpowers/specs/2026-12-08-rust-client-design.md`
- 界面草稿：`docs/superpowers/specs/2026-12-08-mockup.html`，直接用浏览器打开
- 计划：`docs/superpowers/plans/`

草稿和设计不一致时，以设计为准。设计没写清楚的地方，选最简单的做法并在交付说明里写出来。

## 提交前必须通过

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

只改了一个 crate 时，可以先用 `-p <crate>` 快速检查，合并前再跑全量。

## 目录和依赖

| crate | 职责 | 可以依赖 |
|---|---|---|
| `blm` | 程序入口，把其他 crate 组合成界面 | 全部 |
| `blm-ui` | 通用组件和主题，不知道直播和 B 站 | rune |
| `blm-player` | libmpv 封装和画面嵌入 | rune |
| `blm-danmaku` | 弹幕轨道计算，纯计算 | 无 |
| `blm-layout` | 窗格布局，纯计算 | 无 |
| `blm-search` | 文字、拼音、号码的匹配和排序，纯计算 | 无 |
| `blm-api` | B 站接口和直播弹幕协议 | 无 |
| `blm-store` | 本地数据和 cookie 加密 | 无 |

- 除 `blm` 外，`blm-*` 之间互不依赖。需要共用类型时，由 `blm` 负责转换。
- 不使用 gpui，也不使用 rune-kit。组件写在 `blm-ui`。
- Rune 还没有正式版，锁定到一个提交。升级单独提交，根 `Cargo.toml` 里所有 rev 和 patch 一起改。
- 第三方依赖的版本统一写在根 `Cargo.toml` 的 `[workspace.dependencies]`，crate 里用 `workspace = true`。
- 加依赖前先看标准库和已有依赖够不够用。几行能写完的不加依赖。

## 代码风格

格式交给 rustfmt，不手动对抗它。rustfmt 管不到的按下面写。

### 文件和模块

- 一个文件只做一件事。超过约 400 行时，考虑按职责拆开。
- 使用 `foo.rs` + `foo/bar.rs`，不使用 `foo/mod.rs`。
- `lib.rs` 只放 crate 说明、模块声明和公开导出。
- 文件内的顺序：导入、常量、公开类型、它的 `impl`、私有类型和函数、测试。
- 默认私有。跨模块用 `pub(crate)`，只有给其他 crate 用的才 `pub`。

### 导入

分三组，组间空一行：标准库、第三方、`crate` / `super`。不用通配导入，测试里的 `use super::*` 除外。

### 空行

空行用来分段，让人一眼看出步骤：

- 函数、类型、`impl` 块之间空一行。
- 函数体按步骤分段：准备数据、提前返回、主要处理、返回结果，段与段之间空一行。
- 提前返回的判断块后面空一行。
- 紧密相关的几行不要拆开；不要每行都空，也不要连续空两行。
- 结构体字段带文档注释时，字段之间空一行。

```rust
pub fn split(&mut self, pane: PaneId, side: Side) -> Result<PaneId, LayoutError> {
    if self.panes.len() >= MAX_PANES {
        return Err(LayoutError::Full);
    }

    let index = self.index_of(pane)?;
    let (kept, created) = self.panes[index].area.halve(side);

    let id = self.next_id();
    self.panes[index].area = kept;
    self.panes.push(Pane { id, area: created });

    Ok(id)
}
```

### 命名和写法

- 标识符用英文完整单词，不自造缩写。布尔值读起来像判断：`is_live`、`has_audio`。
- 有单位的数值用类型表示（`Duration`、`Pixels`）；做不到时把单位写进名字（`offset_ms`）。
- 有含义的数字写成常量。
- 用枚举表示状态，不用多个互相制约的布尔值。
- 嵌套不超过三层，用提前返回和 `let ... else` 展平。
- 参数优先借用：`&str`、`&[T]`、`&Path`。不为了通过编译随手 `clone()`。
- 链式调用太长、或者闭包里有多个步骤时，拆成有名字的变量或函数。
- 重复出现第三次再抽象。不为将来可能的需求加参数、trait 或配置。

## 注释

注释用中文，写**为什么**，不复述代码在做什么。

- 每个 crate 和模块开头用 `//!` 说明职责和边界，一到三行。
- 公开项都要有 `///`。第一行一句话说清作用；有必要时再写单位、取值范围和边界行为。
- 返回 `Result` 的公开函数，在 `# Errors` 里说明什么情况会失败。
- 绕过第三方问题、协议的特殊规定、看起来多余但不能删的代码，必须写原因，最好附链接。
- 不写装饰性分隔线、修改记录、被注释掉的代码，也不写“设置音量”这种和函数名重复的话。
- 暂时没做完的写 `// TODO: 缺什么、什么条件下补`，不留空实现假装完成。

```rust
// 不好：把音量限制到 100
let volume = volume.min(100);

// 好：mpv 允许超过 100 的软件增益，会破音，所以在这里截断
let volume = volume.min(100);
```

## 错误处理

- 除测试外不用 `unwrap`、`expect`、`panic!`、`todo!`，也不用可能越界的下标访问外部数据。
- 库 crate 用 `thiserror` 定义自己的错误类型；只有 `blm` 用 `anyhow`。
- 错误信息说明在做什么时失败，保留底层错误作为 `#[source]`。
- 不吞掉错误。决定忽略时写明原因。
- 一个窗格或一个直播间出错，不能影响其他的。

## unsafe

- 只允许出现在 `blm-player`，以及 `blm-store` 调用系统加密的地方。其他 crate 用 `#![forbid(unsafe_code)]`。
- 每个 `unsafe` 块只包住必要的调用，前面写 `// SAFETY:`，说明指针有效性、线程和生命周期为什么成立。
- 原始指针不出现在公开接口里。

## 异步和界面

- 界面线程不做网络、磁盘和解码。
- 后台任务的句柄放在拥有它的状态里，状态移除时任务停止。
- `view` 只根据状态生成元素，不改状态、不做耗时的事。后台结果通过 `handle.update` 或 `Waker` 加 `poll` 送回界面线程。
- 列表里的元素、会动的元素和可点的元素都要有稳定的 `key`，不用下标当 key。
- 可点的元素写上 `role`、`label` 和 `focusable(true)`。

### 动画

动画要干脆，不能让人等：

- 悬停和按下的反馈不超过 80 毫秒；菜单、弹层、侧栏不超过 120 毫秒；窗格移动和缩放不超过 160 毫秒。
- 不回弹，弹簧的 `bounce` 固定为 0。退出比进入更快。
- 动画期间照常响应点击和键盘，不排队、不等动画结束。
- 拖动分隔线、滑条和窗口时直接跟手，不加动画。
- 时长统一放在 `blm-ui` 的主题里，不在各处写数字。
- mpv 的回调线程里只发通知，不直接改界面状态，也不调用 mpv 接口。

## 日志和隐私

- 用 `tracing`，不用 `println!` 和 `dbg!`。
- 日志、错误信息、测试数据里不能出现 cookie、`bili_jct`、用户 ID 等个人信息。带 cookie 的类型手写 `Debug`，隐藏内容。
- cookie 只发给 B 站的域名。

## 测试

- 纯计算和协议解析先写测试再实现。
- 测试名说明条件和结果：`split_fails_when_layout_is_full`。
- 一个测试只验证一个行为。
- 单元测试放在同文件的 `mod tests`；超过约 150 行时，移到同名目录的 `tests.rs`。
- 测试不访问网络，不依赖时间和执行顺序。需要真实 B 站或显卡的写成 `examples/`。
- 界面行为用 `rune::Runtime` 测，不开窗口；外观用 `--snap` 截图检查。`--window-script` 会拦截真实鼠标，手动试用时不要带。

## lint

规则在根 `Cargo.toml` 的 `[workspace.lints]`，每个 crate 写 `[lints] workspace = true`。确实要例外时，用 `#[expect(规则, reason = "原因")]` 标在最小范围，不用 `#[allow]`，也不改全局规则。

## 提交

使用“标题 + 正文”，标题遵循 Conventional Commits，scope 用 crate 名去掉 `blm-`：

```text
feat(layout): 支持向四个方向切分窗格

空行后写正文，可省略。说明原因、影响范围或验证情况。
```

- 一次提交只做一件事，并且能通过上面的检查。
- 并行开发时只改自己负责的 crate。需要改根 `Cargo.toml` 时，只加自己用的依赖。
- 不提交 cookie、抓包原文、`libmpv-2.dll` 和编译产物。
