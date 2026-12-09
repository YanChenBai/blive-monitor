//! 登录用的网页窗口, 由 `blm.exe --login <目录>` 在单独的进程里打开
//!
//! Rune 不提供窗口句柄, 一个进程也只能有一个事件循环, 所以不和主窗口放在一起

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use blm_api::{Credential, USER_AGENT};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebView, WebViewBuilder};

/// 让程序打开登录窗口而不是主窗口的参数, 后面跟网页数据目录
pub(crate) const ARGUMENT: &str = "--login";

/// B 站官方的登录页
const LOGIN_PAGE: &str = "https://passport.bilibili.com/login";

/// 读取这个地址的 cookie, 登录后的 cookie 都设在 `.bilibili.com` 上
const COOKIE_PAGE: &str = "https://www.bilibili.com";

/// 隔这么久检查一次有没有登录成功
const CHECK_INTERVAL: Duration = Duration::from_millis(500);

/// 登录窗口的大小, 放得下登录页的二维码和密码登录
const WINDOW_SIZE: (f64, f64) = (960.0, 680.0);

/// 打开登录窗口并等它关闭, 返回登录后的 cookie, 没有登录就关掉时返回 `None`
///
/// 会一直阻塞, 只在后台线程调用
///
/// # Errors
///
/// 清理旧的网页数据, 启动登录进程或读取它的输出失败时返回错误
pub(crate) fn wait_for_login(data_directory: &Path) -> anyhow::Result<Option<String>> {
    // 旧数据里可能留着过期的 cookie, 会被当成已经登录
    match fs::remove_dir_all(data_directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        result => result.context("清理旧的网页数据失败")?,
    }

    let program = std::env::current_exe().context("找不到程序的路径")?;
    let mut child = Command::new(program)
        .arg(ARGUMENT)
        .arg(data_directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("打开登录窗口失败")?;

    let mut output = String::new();
    child
        .stdout
        .take()
        .context("登录窗口没有输出")?
        .read_to_string(&mut output)
        .context("读取登录结果失败")?;
    child.wait().context("等待登录窗口关闭失败")?;

    let cookie = output.trim();

    Ok((!cookie.is_empty()).then(|| cookie.to_owned()))
}

/// 在登录进程里打开窗口, 登录成功后把 cookie 写到标准输出并退出
///
/// 用户关掉窗口时什么也不输出
///
/// # Errors
///
/// 创建窗口或网页失败时返回错误; 成功时不会返回
pub(crate) fn run_window(data_directory: &Path) -> anyhow::Result<()> {
    exit_with_parent();

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("登录 B 站")
        .with_inner_size(LogicalSize::new(WINDOW_SIZE.0, WINDOW_SIZE.1))
        .build(&event_loop)
        .context("创建登录窗口失败")?;
    let mut context = WebContext::new(Some(data_directory.to_path_buf()));
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(LOGIN_PAGE)
        .with_user_agent(USER_AGENT)
        .build(&window)
        .context("创建登录网页失败")?;

    event_loop.run(move |event, _, control_flow| {
        // 窗口和网页数据要和网页活得一样久
        let _alive = (&window, &context);

        match event {
            Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. }) => {
                *control_flow = match check(&webview) {
                    Some(cookie) => {
                        send(&cookie);
                        ControlFlow::Exit
                    }
                    None => ControlFlow::WaitUntil(Instant::now() + CHECK_INTERVAL),
                };
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    })
}

/// 主程序退出时输入管道会关闭, 这时登录窗口也跟着关掉
fn exit_with_parent() {
    thread::spawn(|| {
        // 读到什么或者读取失败都说明管道不能用了, 结果一样
        let _closed = io::stdin().read_to_end(&mut Vec::new());
        std::process::exit(0);
    });
}

/// 网页里的 cookie 已经完整时返回它们
fn check(webview: &WebView) -> Option<String> {
    let cookies = match webview.cookies_for_url(COOKIE_PAGE) {
        Ok(cookies) => cookies,
        Err(error) => {
            tracing::warn!("读取网页 cookie 失败：{error}");
            return None;
        }
    };
    let cookie = cookies
        .iter()
        .map(|cookie| format!("{}={}", cookie.name(), cookie.value()))
        .collect::<Vec<_>>()
        .join("; ");

    Credential::parse(&cookie).is_ok().then_some(cookie)
}

/// 把 cookie 交给主程序
fn send(cookie: &str) {
    let mut output = io::stdout().lock();

    if let Err(error) = writeln!(output, "{cookie}").and_then(|()| output.flush()) {
        tracing::error!("把登录结果交给主程序失败：{error}");
    }
}
