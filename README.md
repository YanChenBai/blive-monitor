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

编译时 `libmpv-2.dll` 会被复制到 `target/<profile>/` 里的程序旁边。程序只从自己所在的文件夹加载它, 分发时和 `blm.exe` 放在一起; 缺少时窗格里显示"无法播放", 放好后点刷新即可

Rust 版本由 `rust-toolchain.toml` 指定。开发命令集中在 `justfile`，可以用 WinGet 安装 `just`。

```powershell
winget install --id Casey.Just --exact
```

安装后打开新的终端，在仓库目录运行以下命令。

```powershell
just                          # 列出开发命令
just run                      # 启动客户端
just check                    # 运行提交前的检查
just test-crate blm-layout    # 测试指定 crate
just gallery                  # 打开组件示例
just snap "gallery menu.png"  # 截取菜单场景
```

## 文档

- [开发指南](./AGENTS.md)
- [设计](./docs/design.md)
- [开发计划](./docs/roadmap.md)

## 感谢

- [Rune](https://github.com/anomalyco/rune)
- [mpv](https://mpv.io)
