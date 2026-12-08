//! 主窗口。目前只有空白背景，窗格页完成后接到这里。

use rune::{App, AppSpec, Cx, El, Titlebar, col, oklch, text};

const INITIAL_SIZE: (f32, f32) = (1280.0, 720.0);
const TITLEBAR_HEIGHT: f32 = 32.0;

/// 打开主窗口，直到它关闭才返回。
pub(crate) fn run() {
    let spec = AppSpec::new("Blive Monitor", INITIAL_SIZE, MainWindow::default, view);

    // TODO: 自己的窗口按钮做好后，用 `controls(false)` 去掉 Rune 画的那一组
    App::new(spec)
        .titlebar(Titlebar::new(TITLEBAR_HEIGHT))
        .run();
}

#[derive(Default)]
struct MainWindow;

fn view(_window: &MainWindow, _cx: &mut Cx<MainWindow>) -> El {
    let background = oklch(0.141, 0.005, 285.8);
    let muted = oklch(0.705, 0.015, 286.1);

    col()
        .w_full()
        .h_full()
        .center()
        .fill(background)
        .window_drag()
        .child(text("Blive Monitor").color(muted))
}
