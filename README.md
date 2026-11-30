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
- `packages/rpc` 定义跨应用共用的 oRPC 契约与客户端类型。

当前分支提供可启动的桌面壳。直播与视频播放、账号、弹幕、监控布局和播放列表会随功能逐步接入。

## 桌面基础设施

首页由 Vue Router 加载，使用 Pinia Colada 查询 `app.getInfo`。请求经 preload 转交的 MessagePort 到达主进程。主进程仅接受桌面窗口主页面传入的端口。

桌面启动时，主进程使用 Drizzle 和 `node:sqlite` 打开 Electron 用户数据目录下的 `blive-monitor.sqlite`，启用 WAL，并在退出时关闭连接。业务功能接入时再添加相应的表和迁移。

## 账号会话

每个账号使用独立的持久化 Electron Session。登录 WebView 和业务请求共用该账号的 Session。业务请求在主进程使用 `session.fetch`，由 Chromium 管理和附带 Cookie，尽量避免应用直接读取 Cookie。
