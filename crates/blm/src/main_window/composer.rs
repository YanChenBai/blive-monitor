//! 发弹幕的输入框: 打开, 发送, 关闭时保留没发的文字

use blm_api::{ApiError, Client, Message as Danmaku};
use blm_layout::PaneId;
use blm_ui::{Glass, disabled, glass, icon_button, icons, text_field, theme};
use rune::{El, Key, KeyEvent, Side, TextEdit, Tx, row, text};

use super::{MainWindow, controls};
use crate::background::{Message, Outbox, Task};
use crate::live::Live;

/// 还没查到字数上限时用的值, 是 B 站给普通账号的上限
const DEFAULT_LIMIT: usize = 20;

/// 输入框最宽多少, 窗格窄时跟着变窄
const MAX_WIDTH: f32 = 460.0;

/// 输入框和窗格左右边缘至少保留的距离
const MARGIN: f32 = 10.0;

/// 输入框上发言账号头像的大小
const AVATAR: f32 = 26.0;

/// 输入框的标识, 打开时把焦点放在这里
const INPUT: &str = "composer/input";

/// 发弹幕的输入框, 整个窗口只有一个
#[derive(Default)]
pub(super) struct Composer {
    /// 属于哪个窗格和哪个直播间, 没打开过时为空
    target: Option<Target>,

    /// 输入的文字, 关闭后保留, 下次在同一个直播间打开时还在
    pub(super) edit: TextEdit,

    /// 是否显示
    is_open: bool,

    /// 当前账号在这个直播间一条弹幕最多多少字, 还没查到时为空
    limit: Option<usize>,

    /// 正在查询字数上限
    limit_request: Option<Task>,

    /// 正在发送, 一次只发一条
    sending: Option<Task>,
}

/// 输入框对应的位置
#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    /// 输入框显示在这个窗格里
    pane: PaneId,

    /// 真实房间号, 发送和查询上限都要用它
    room_id: u64,
}

impl Composer {
    /// 是否显示
    pub(super) fn is_open(&self) -> bool {
        self.is_open
    }

    /// 字数上限, 没查到时用默认值
    fn limit(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_LIMIT)
    }

    /// 是否在这个窗格里显示
    fn is_open_in(&self, pane: PaneId) -> bool {
        self.is_open && self.target.is_some_and(|target| target.pane == pane)
    }
}

impl MainWindow {
    /// 在窗格上打开输入框; 没有登录时打开登录窗口
    ///
    /// 同一个直播间保留上次没发的文字, 换了直播间就清空
    pub(super) fn open_composer(&mut self, pane: PaneId, tx: &mut Tx) {
        if self.accounts.default_account().is_none() {
            self.log_in(tx);
            return;
        }
        let Some(room_id) = self.panes.get(pane).and_then(room_of) else {
            return;
        };

        let target = Target { pane, room_id };
        if self.composer.target != Some(target) {
            self.composer = Composer {
                target: Some(target),
                ..Composer::default()
            };
            self.request_limit(room_id);
        }

        self.flyout.close();
        self.composer.is_open = true;
        tx.focus(INPUT, false);
    }

    /// 收起输入框, 保留没发的文字
    pub(super) fn close_composer(&mut self) {
        self.composer.is_open = false;
    }

    /// 换了默认账号后字数上限可能不同, 重新查询
    pub(super) fn reset_composer(&mut self) {
        self.composer.limit = None;
        if let Some(target) = self.composer.target {
            self.request_limit(target.room_id);
        }
    }

    /// 处理字数上限的查询结果
    pub(super) fn receive_limit(&mut self, room_id: u64, result: Result<usize, ApiError>) {
        self.composer.limit_request = None;
        if self.composer.target.map(|target| target.room_id) != Some(room_id) {
            return;
        }

        match result {
            Ok(limit) => self.composer.limit = Some(limit),
            // 查不到时用默认上限, 真的超了 B 站会拒绝并给出原因
            Err(error) => tracing::warn!("查询弹幕字数上限失败：{error}"),
        }
    }

    /// 处理发送结果: 成功后清空, 可以接着发; 失败时保留文字并提示原因
    pub(super) fn receive_sent(&mut self, room_id: u64, result: Result<(), ApiError>, tx: &mut Tx) {
        self.composer.sending = None;

        match result {
            Ok(()) => {
                if self.composer.target.map(|target| target.room_id) == Some(room_id) {
                    self.composer.edit = TextEdit::default();
                }
            }
            Err(error) => self.show_notice(format!("发送失败：{error}"), tx),
        }
    }

    /// 在后台发送输入的文字
    fn send_danmaku(&mut self) {
        let Some(target) = self.composer.target else {
            return;
        };
        let Some(services) = &self.services else {
            return;
        };
        let text = self.composer.edit.text.trim().to_owned();
        if self.composer.sending.is_some() || !can_send(&text, self.composer.limit()) {
            return;
        }

        let outbox = services.background.outbox();
        let client = services.client.clone();
        let task = send(client, target.room_id, text, outbox);
        self.composer.sending = Some(services.background.spawn(task));
    }

    /// 在后台查询字数上限
    fn request_limit(&mut self, room_id: u64) {
        let Some(services) = &self.services else {
            return;
        };

        let outbox = services.background.outbox();
        let client = services.client.clone();
        let task = async move {
            let result = client.danmaku_limit(room_id).await;
            outbox.send(Message::DanmakuLimit(room_id, result));
        };
        self.composer.limit_request = Some(services.background.spawn(task));
    }
}

/// 发送一条文字弹幕, 把结果送回界面线程
async fn send(client: Client, room_id: u64, text: String, outbox: Outbox) {
    let result = client.send_danmaku(room_id, &Danmaku::Text(text)).await;

    outbox.send(Message::DanmakuSent(room_id, result));
}

/// 直播间的真实房间号, 还没查到直播间信息时为空
fn room_of(live: &Live) -> Option<u64> {
    live.room.as_ref().map(|room| room.id)
}

/// 去掉首尾空白后不为空, 并且没有超过上限
///
/// B 站按字计算长度, 所以用字符数而不是字节数
fn can_send(text: &str, limit: usize) -> bool {
    let length = text.trim().chars().count();

    length > 0 && length <= limit
}

/// 窗格里的输入框, 在控制条上方, 没打开时返回 `None`
///
/// 从左到右是发言账号的头像, 输入框, 字数和发送按钮
pub(super) fn view(window: &MainWindow, pane: PaneId, width: f32) -> Option<El> {
    if !window.composer.is_open_in(pane) {
        return None;
    }
    let account = window.accounts.default_account()?;

    let composer = &window.composer;
    let limit = composer.limit();
    let length = composer.edit.text.trim().chars().count();
    let count_color = if length > limit {
        theme::DANGER
    } else {
        theme::MUTED
    };
    let count = text(format!("{length}/{limit}"))
        .font(theme::TEXT_SMALL)
        .color(count_color)
        .nowrap();

    let input = text_field(INPUT, "发个弹幕", &composer.edit)
        .grow(1.0)
        .min_w(0.0)
        .autofocus()
        .on_edit(|window: &mut MainWindow| &mut window.composer.edit)
        .on_input_key(handle_key)
        .on_submit(|window: &mut MainWindow, _| window.send_danmaku())
        .on_focus_change(|window: &mut MainWindow, is_focused, _| {
            // 没写东西时点别处就收起, 写了东西要按 Esc 才收起, 免得误点丢掉
            if !is_focused && window.composer.edit.text.trim().is_empty() {
                window.close_composer();
            }
        });
    let is_sending = composer.sending.is_some();
    let send = icon_button("composer/send", &icons::SEND, "发送")
        .on_press(|window: &mut MainWindow| window.send_danmaku());
    let send = disabled(send, is_sending || !can_send(&composer.edit.text, limit));

    let bar = row()
        .key("composer")
        .w((width - MARGIN * 2.0).min(MAX_WIDTH))
        .items_center()
        .gap(8.0)
        .padding(theme::CAPSULE_PADDING)
        .pr(theme::CAPSULE_PADDING + 2.0)
        .radius(theme::CAPSULE / 2.0 + theme::CAPSULE_PADDING)
        .help_side(Side::Top)
        .child(
            window
                .picture(&account.name, &account.avatar_url, AVATAR)
                .help(format!("发言账号：{}", account.name)),
        )
        .child(input)
        .child(count)
        .child(send);

    Some(
        row()
            .pin(Some(0.0), None, Some(0.0), Some(controls::HEIGHT))
            .justify_center()
            .child(glass(bar, Glass::Regular)),
    )
}

/// Esc 收起输入框, 保留文字; 其他按键交给输入框
///
/// 要在输入框处理之前拦下, 否则 Esc 只会让输入框失去焦点
fn handle_key(window: &mut MainWindow, event: &KeyEvent, _: &mut Tx) -> bool {
    if event.key != Key::Escape {
        return false;
    }

    window.close_composer();

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_text_cannot_be_sent() {
        assert!(!can_send("  ", 20));
    }

    #[test]
    fn text_over_the_limit_cannot_be_sent() {
        assert!(!can_send("一二三", 2));
    }

    #[test]
    fn limit_counts_characters_not_bytes() {
        assert!(can_send("一二三", 3));
    }
}
