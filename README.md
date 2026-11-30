# Blive Monitor

B 站直播监控与播放列表桌面工具。

## 开发

需要 Node.js 24 或更新版本及 [Vite Plus](https://viteplus.dev/)。

```sh
vp install
vp run dev
```

`vp run ci` 运行格式、lint、类型检查和构建。单独构建可用 `vp run build`，桌面产物位于 `apps/desktop/out/`。

## 工作区

- `apps/desktop` 使用 Veldora、Electron、Vue 和 Tailwind CSS v4。
- `apps/` 后续加入采集与遥控应用。
- `packages/` 存放跨应用复用的业务模块与 oRPC 契约。

当前分支提供可启动的桌面壳。直播与视频播放、账号、弹幕、监控布局和播放列表会随功能逐步接入。

## 账号会话

每个账号使用独立的持久化 Electron Session。登录 WebView 和业务请求共用该账号的 Session。业务请求在主进程使用 `session.fetch`，由 Chromium 管理和附带 Cookie，尽量避免应用直接读取 Cookie。
