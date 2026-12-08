<div align="center">
  <img src="./assets/icon.png" alt="icon" width="80">
  <h1>Blive Monitor</h1>
  <p>极简的 B 站客户端，一个窗口同时看多个直播间</p>
</div>

> 正在用 Rust + libmpv + Rune 重写，还不能使用。旧的 Electron 版在 `main` 分支。

## 开发

需要 Windows 11 和 Visual Studio 2022 的 C++ 生成工具。Rust 版本由 `rust-toolchain.toml` 指定。

```sh
cargo run
```

代码规范见 [AGENTS.md](./AGENTS.md)，设计见 [docs/superpowers/specs](./docs/superpowers/specs)。

## 感谢

- [Rune](https://github.com/anomalyco/rune)
- [mpv](https://mpv.io)
- [bilibili-API-collect](https://github.com/SocialSisterYi/bilibili-API-collect)
