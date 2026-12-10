//! 拖标题栏移动独立窗口, 自己跟着鼠标设置位置
//!
//! 不用系统的移动 (`window_drag`): Windows 移动窗口时进入模态循环, 这期间 Rune 只给被移动的
//! 窗口续帧, 其他窗口的画面会卡顿. 自己移动不进入模态循环, 所有窗口照常画; 代价是没有
//! 拖到屏幕边缘的贴靠. 最大化时仍用系统的移动, 拖动会先还原窗口

use rune::{Drag, Phase};

use crate::live::LiveId;
use crate::main_window::MainWindow;

impl MainWindow {
    /// 处理在独立窗口标题栏上的拖动
    pub(super) fn drag_popout(&mut self, live: LiveId, drag: &Drag) {
        let Some(screen) = drag.screen_point() else {
            return;
        };
        let Some(popout) = self
            .popouts
            .iter_mut()
            .find(|popout| popout.live.id == live)
        else {
            return;
        };

        match drag.phase {
            Phase::Down => popout.grab = popout.pixels.map(|frame| grab(screen, frame)),
            Phase::Move => {
                // 还不知道窗口在哪时按下的, 不知道鼠标抓在窗口的哪里, 不移动
                if let Some(offset) = popout.grab {
                    popout.handle.set_position(frame_at(screen, offset));
                }
            }
            Phase::Up => popout.grab = None,
        }
    }
}

/// 按下时鼠标在窗口里的位置: 鼠标 `screen` 减去窗口左上角 `frame`, 都是物理像素
fn grab(screen: (i32, i32), frame: (i32, i32)) -> (i32, i32) {
    (screen.0 - frame.0, screen.1 - frame.1)
}

/// 鼠标在 `screen` 时窗口左上角应该在哪, 鼠标保持抓在窗口的同一处
fn frame_at(screen: (i32, i32), grab: (i32, i32)) -> (i32, i32) {
    (screen.0 - grab.0, screen.1 - grab.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_keeps_the_same_point_under_the_pointer() {
        let offset = grab((500, 320), (400, 300));
        assert_eq!(frame_at((900, 720), offset), (800, 700));
    }
}
