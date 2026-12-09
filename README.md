<div align="center">
  <img src="./assets/icon.png" alt="icon" width="80">
  <h1>Blive Monitor</h1>
  <p>极简的 B 站客户端, 一个窗口同时看多个直播间</p>
</div>

> 正在开发, 还没有发布版; 进度见 [开发计划](./docs/roadmap.md)

## 开发

需要:

- Windows 11
- Visual Studio 2022 的 C++ 生成工具
- 带 D3D11 渲染接口的 `libmpv-2.dll`, 放到 `vendor/mpv/`

Rust 版本由 `rust-toolchain.toml` 指定

```sh
cargo run
```

## 文档

- [开发指南](./AGENTS.md)
- [设计](./docs/design.md)
- [开发计划](./docs/roadmap.md)

## 感谢

- [Rune](https://github.com/anomalyco/rune)
- [mpv](https://mpv.io)
