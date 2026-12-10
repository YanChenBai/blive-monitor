//! 窗格底部常驻的弹幕输入框: 草稿, 字数上限和发送

use std::collections::HashMap;

use blm_api::{ApiError, Client, EmoticonPackage, Message as Danmaku};
use blm_ui::{capsule, disabled, floating, icon_button, icons, pressable, theme};
use rune::{Align, Color, El, Key, KeyEvent, Side, TextEdit, Tx, text, text_input};

use super::{MainWindow, Overlay, controls, pane, senders};
use crate::background::{Message, Outbox, Task};
use crate::live::{Live, LiveId};

/// 还没查到字数上限时用的值
///
/// B 站按用户等级给 20 到 40 字, 多数账号是 40; 真的超了 B 站会拒绝并给出原因
const DEFAULT_LIMIT: usize = 40;

/// 输入框最宽多少, 窗格宽时不会拉得太长
pub(super) const MAX_WIDTH: f32 = 420.0;

/// 输入框胶囊最窄多少: 头像, 能看清几个字的输入区, 字数, 表情和发送
///
/// 控制条放不下这么宽时改用发弹幕按钮
pub(super) const MIN_BAR_WIDTH: f32 = 300.0;

/// 输入区最窄多少, 再窄就看不见输入的字
const INPUT_MIN_WIDTH: f32 = 100.0;

/// 输入框分到的空余宽度是两边空白的几倍
const BAR_GROW: f32 = 6.0;

/// 输入框胶囊上加的一层黑色的不透明度
const BAR_SHADE: f32 = 0.5;

/// 占位文字的颜色, 比一般的淡色亮, 在暗底上也看得清
const PLACEHOLDER: Color = theme::MUTED;

/// 窄窗格里输入弹层的宽度
const POPOVER_WIDTH: f32 = 300.0;

/// 选中文字的底色不透明度
const SELECTION_OPACITY: f32 = 0.25;

/// 各个直播间的草稿和发送状态, 以真实房间号为键
///
/// 草稿跟着直播间走, 窗格换了位置也还在
#[derive(Default)]
pub(super) struct Composer {
    /// 没发出去的文字
    drafts: HashMap<u64, TextEdit>,

    /// 当前账号在直播间一条弹幕最多多少字
    limits: HashMap<u64, usize>,

    /// 正在查询字数上限
    limit_requests: HashMap<u64, Task>,

    /// 正在发送, 每个直播间一次只发一条
    sending: HashMap<u64, Task>,

    /// 当前账号在直播间能用的表情
    pub(super) emoticons: HashMap<u64, Vec<EmoticonPackage>>,

    /// 正在查询表情
    pub(super) emoticon_requests: HashMap<u64, Task>,

    /// 表情弹层里选中的第几个表情包, 没选过时显示第一个
    pub(super) emoticon_tab: Option<usize>,

    /// 正在输入的窗格, 这时控件不隐藏
    focused: Option<LiveId>,
}

impl Composer {
    /// 是否有输入框正在输入
    pub(super) fn is_focused(&self) -> bool {
        self.focused.is_some()
    }

    /// 是否在这个窗格里输入
    pub(super) fn is_focused_in(&self, live_id: LiveId) -> bool {
        self.focused == Some(live_id)
    }

    /// 直播间的字数上限, 没查到时用默认值
    fn limit(&self, room_id: u64) -> usize {
        self.limits.get(&room_id).copied().unwrap_or(DEFAULT_LIMIT)
    }

    /// 直播间的草稿
    #[cfg(test)]
    pub(super) fn draft(&self, room_id: u64) -> Option<&str> {
        self.drafts.get(&room_id).map(|draft| draft.text.as_str())
    }

    /// 在直播间草稿的光标处插入文字
    pub(super) fn insert(&mut self, room_id: u64, text: &str) {
        self.drafts.entry(room_id).or_default().insert(text);
    }

    /// 直播间正在发送
    pub(super) fn is_sending(&self, room_id: u64) -> bool {
        self.sending.contains_key(&room_id)
    }
}

impl MainWindow {
    /// 打开窄窗格的输入弹层并把焦点放进去; 没有登录时打开登录窗口
    fn open_compose(&mut self, live_id: LiveId, room_id: u64, tx: &mut Tx) {
        if self.accounts.default_account().is_none() {
            self.log_in(tx);
            return;
        }

        self.flyout.close();
        self.overlay = Some(Overlay::Composer { live_id, room_id });
        tx.focus(input_key(live_id), false);
    }

    /// 把焦点放到窗格的输入框; 没有登录时打开登录窗口
    pub(super) fn focus_composer(&mut self, live_id: LiveId, tx: &mut Tx) {
        if self.accounts.default_account().is_none() {
            self.log_in(tx);
            return;
        }

        self.flyout.close();
        tx.focus(input_key(live_id), false);
    }

    /// 直播间换了发弹幕的账号, 上限和表情要重新查询
    pub(super) fn forget_account_limits(&mut self, room_id: u64) {
        let composer = &mut self.composer;
        composer.limits.remove(&room_id);
        composer.limit_requests.remove(&room_id);
        composer.emoticons.remove(&room_id);
        composer.emoticon_requests.remove(&room_id);
    }

    /// 换了默认账号后上限和表情都可能不同, 重新查询
    pub(super) fn reset_composer(&mut self) {
        let composer = &mut self.composer;
        composer.limits.clear();
        composer.limit_requests.clear();
        composer.emoticons.clear();
        composer.emoticon_requests.clear();
    }

    /// 处理字数上限的查询结果
    pub(super) fn receive_limit(&mut self, room_id: u64, result: Result<usize, ApiError>) {
        self.composer.limit_requests.remove(&room_id);

        match result {
            Ok(limit) => {
                self.composer.limits.insert(room_id, limit);
            }
            // 查不到时用默认上限
            Err(error) => tracing::warn!("查询弹幕字数上限失败：{error}"),
        }
    }

    /// 处理发送结果: 成功后清空草稿; 失败时保留文字并提示原因
    pub(super) fn receive_sent(
        &mut self,
        room_id: u64,
        danmaku: Danmaku,
        result: Result<(), ApiError>,
        tx: &mut Tx,
    ) {
        self.composer.sending.remove(&room_id);

        if let Err(error) = result {
            self.show_notice(format!("发送失败：{error}"), tx);
            return;
        }

        // 发送期间又改了文字时不清空, 免得丢掉新写的
        let Danmaku::Text(sent) = danmaku else {
            return;
        };
        if let Some(draft) = self.composer.drafts.get_mut(&room_id)
            && draft.text.trim() == sent
        {
            *draft = TextEdit::default();
        }
    }

    /// 在后台发送一条弹幕, 正在发送时忽略
    pub(super) fn send_danmaku(&mut self, room_id: u64, danmaku: Danmaku) {
        let Some(services) = &self.services else {
            return;
        };
        if self.composer.is_sending(room_id) {
            return;
        }

        let Some(client) = self.sender_client(room_id) else {
            return;
        };

        let outbox = services.background.outbox();
        let task = services
            .background
            .spawn(send(client, room_id, danmaku, outbox));
        self.composer.sending.insert(room_id, task);
    }

    /// 发送草稿, 空的或超过上限时什么也不做
    fn send_draft(&mut self, room_id: u64) {
        let text = self
            .composer
            .drafts
            .get(&room_id)
            .map(|draft| draft.text.trim().to_owned())
            .unwrap_or_default();
        if !can_send(&text, self.composer.limit(room_id)) {
            return;
        }

        self.send_danmaku(room_id, Danmaku::Text(text));
    }

    /// 输入框得到或失去焦点; 第一次输入时查询这个直播间的字数上限
    fn composer_focused(&mut self, live_id: LiveId, room_id: u64, is_focused: bool) {
        if is_focused {
            self.composer.focused = Some(live_id);
            self.request_limit(room_id);
        } else if self.composer.focused == Some(live_id) {
            self.composer.focused = None;
        }
    }

    /// 在后台查询字数上限, 查过或正在查时什么也不做
    fn request_limit(&mut self, room_id: u64) {
        let Some(services) = &self.services else {
            return;
        };
        let composer = &self.composer;
        if composer.limits.contains_key(&room_id) || composer.limit_requests.contains_key(&room_id)
        {
            return;
        }

        let Some(client) = self.sender_client(room_id) else {
            return;
        };

        let outbox = services.background.outbox();
        let task = services.background.spawn(async move {
            let result = client.danmaku_limit(room_id).await;
            outbox.send(Message::DanmakuLimit(room_id, result));
        });
        self.composer.limit_requests.insert(room_id, task);
    }
}

/// 发送一条弹幕, 把结果送回界面线程
async fn send(client: Client, room_id: u64, danmaku: Danmaku, outbox: Outbox) {
    let result = client.send_danmaku(room_id, &danmaku).await;

    outbox.send(Message::DanmakuSent(room_id, danmaku, result));
}

/// 去掉首尾空白后不为空, 并且没有超过上限
///
/// B 站按字计算长度, 所以用字符数而不是字节数
fn can_send(text: &str, limit: usize) -> bool {
    let length = text.trim().chars().count();

    length > 0 && length <= limit
}

/// 窗格里输入框的标识
pub(super) fn input_key(live_id: LiveId) -> String {
    format!("composer/{live_id:?}/input")
}

/// 表情按钮的标识, 表情弹层对齐它
pub(super) fn emoticon_button_key(live_id: LiveId) -> String {
    format!("composer/{live_id:?}/emoticons")
}

/// 控制条中间的输入框; 还没有直播间信息或者窗格太窄时返回 `None`
///
/// 从左到右是输入框, 字数, 表情和发送; 没有登录时是一个登录按钮
///
/// `is_inline` 为假时控制条放不下, 不显示
pub(super) fn view(
    window: &MainWindow,
    live_id: LiveId,
    live: &Live,
    is_inline: bool,
) -> Option<El> {
    let room_id = live.room.as_ref()?.id;
    if !is_inline {
        return None;
    }

    // 两边的空白各占一份, 输入框占大头, 窗格宽时到上限为止, 留在中间
    Some(
        input_bar(window, live_id, room_id)
            .grow(BAR_GROW)
            .min_w(MIN_BAR_WIDTH)
            .max_w(MAX_WIDTH),
    )
}

/// 控制条放不下输入框时, 在右边胶囊里放一个按钮, 点开弹层输入
pub(super) fn compose_button(live_id: LiveId, live: &Live, is_inline: bool) -> Option<El> {
    let room_id = live.room.as_ref()?.id;
    if is_inline {
        return None;
    }

    Some(
        icon_button(compose_button_key(live_id), &icons::COMPOSE, "发弹幕").on_press_tx(
            move |window: &mut MainWindow, tx: &mut Tx| window.open_compose(live_id, room_id, tx),
        ),
    )
}

/// 窄窗格里输入用的弹层, 挂在发弹幕按钮上面
///
/// 输入框本身就是一条胶囊, 直接浮在上面, 不再套弹层的底板; 和下面的设置胶囊右边对齐
pub(super) fn popover_view(window: &MainWindow, live_id: LiveId, room_id: u64) -> El {
    floating(
        format!("composer/{live_id:?}/popover"),
        controls::settings_key(live_id),
        Side::Top,
        Align::End,
        input_bar(window, live_id, room_id).w(POPOVER_WIDTH),
        MainWindow::close_overlay,
    )
    .hover_group_shared(pane::hover_group(live_id))
}

/// 发弹幕按钮的标识, 窄窗格的输入弹层和表情弹层对齐它
pub(super) fn compose_button_key(live_id: LiveId) -> String {
    format!("composer/{live_id:?}/compose")
}

/// 输入框所在的胶囊: 输入框, 字数, 表情和发送; 没有登录时是一个登录按钮
fn input_bar(window: &MainWindow, live_id: LiveId, room_id: u64) -> El {
    let key = format!("composer/{live_id:?}");
    let Some(account) = window.sender(room_id) else {
        let log_in = pressable(rune::row(), format!("{key}/login"), "登录后发弹幕")
            .grow(1.0)
            .h(theme::ICON_BUTTON)
            .px(12.0)
            .radius(theme::ICON_BUTTON / 2.0)
            .hover_fill(theme::HOVER_FILL)
            .align_y(Align::Center)
            .on_press_tx(|window: &mut MainWindow, tx: &mut Tx| window.log_in(tx))
            .child(text("登录后发弹幕").font(theme::TEXT).color(PLACEHOLDER));
        return bar(key, [log_in]);
    };

    let composer = &window.composer;
    let empty = TextEdit::default();
    let draft = composer.drafts.get(&room_id).unwrap_or(&empty);
    let limit = composer.limit(room_id);
    let length = draft.text.trim().chars().count();

    let input = text_input(draft, theme::TEXT)
        .key(input_key(live_id))
        .single_line()
        .label(format!("以 {} 的身份发弹幕", account.name))
        .placeholder("发个弹幕 (Enter)", PLACEHOLDER)
        .color(theme::FOREGROUND)
        .caret(
            theme::FOREGROUND,
            theme::FOREGROUND.alpha(SELECTION_OPACITY),
        )
        .without_field_menu()
        .grow(1.0)
        .min_w(INPUT_MIN_WIDTH)
        .h(theme::ICON_BUTTON)
        .px(12.0)
        .align_y(Align::Center)
        .on_edit(move |window: &mut MainWindow| window.composer.drafts.entry(room_id).or_default())
        .on_input_key(handle_key)
        .on_submit(move |window: &mut MainWindow, _| window.send_draft(room_id))
        .on_focus_change(move |window: &mut MainWindow, is_focused, _| {
            window.composer_focused(live_id, room_id, is_focused);
        });

    // 没写字时不显示字数, 输入框更干净
    let count = (length > 0).then(|| {
        let color = if length > limit {
            theme::DANGER
        } else {
            theme::MUTED
        };
        text(format!("{length}/{limit}"))
            .font(theme::TEXT_SMALL)
            .color(color)
            .nowrap()
            .pr(4.0)
    });

    let emoticons = icon_button(emoticon_button_key(live_id), &icons::EMOTICON, "表情")
        .on_press(move |window: &mut MainWindow| window.open_emoticons(live_id, room_id));
    let send = icon_button(format!("{key}/send"), &icons::SEND, "发送")
        .on_press(move |window: &mut MainWindow| window.send_draft(room_id));
    let can_send_now = !composer.is_sending(room_id) && can_send(&draft.text, limit);
    let send = disabled(send, !can_send_now);

    let sender = senders::button(window, live_id, account);
    let children = [sender, input]
        .into_iter()
        .chain(count)
        .chain([emoticons, send]);

    bar(key, children)
}

/// 输入框外面的胶囊, 和两边的按钮胶囊一样高
///
/// 比按钮胶囊暗一些: 画面很亮时, 半透明的玻璃上看不清占位文字
fn bar(key: String, children: impl IntoIterator<Item = El>) -> El {
    capsule(key, children)
        .items_center()
        .fill(Color::BLACK.alpha(BAR_SHADE))
}

/// Esc 让输入框失去焦点, 草稿保留; 其他按键交给输入框
///
/// 要在输入框处理之前拦下, 否则 Esc 还会传给窗口
fn handle_key(window: &mut MainWindow, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key != Key::Escape {
        return false;
    }

    tx.blur();
    // 窄窗格的输入弹层也一起关上
    if matches!(window.overlay, Some(Overlay::Composer { .. })) {
        window.close_overlay();
    }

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
