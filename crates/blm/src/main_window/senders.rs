//! 发弹幕用哪个账号: 每个直播间单独选, 输入框左边的头像点开弹层切换

use blm_api::Client;
use blm_ui::{icons, list_item, popover, pressable, theme};
use rune::{Align, El, Side, col, icon, spacer, text};

use super::{MainWindow, Overlay, composer, lives_mut, pane};
use crate::accounts::{AccountId, SavedAccount};
use crate::live::LiveId;

/// 输入框里头像的大小, 比按钮小一圈
const AVATAR: f32 = 24.0;

/// 弹层里头像的大小
const LIST_AVATAR: f32 = 28.0;

/// 弹层的宽度
const WIDTH: f32 = 220.0;

/// 选中标记的大小
const CHECK: f32 = 16.0;

impl MainWindow {
    /// 在直播间发弹幕用的账号: 选过并且还能用时是它, 否则是默认账号
    pub(super) fn sender(&self, room_id: u64) -> Option<&SavedAccount> {
        self.chosen_sender(room_id)
            .and_then(|id| self.accounts.account(id))
            .or_else(|| self.accounts.default_account())
    }

    /// 用发弹幕的账号请求的客户端; 是默认账号时直接用共用的客户端
    pub(super) fn sender_client(&self, room_id: u64) -> Option<Client> {
        let services = self.services.as_ref()?;
        let Some(id) = self.chosen_sender(room_id) else {
            return Some(services.client.clone());
        };
        let credential = self.accounts.credential(id)?;

        match Client::new(Some(credential)) {
            Ok(client) => Some(client),
            Err(error) => {
                tracing::warn!("创建发弹幕的客户端失败：{error}");
                None
            }
        }
    }

    /// 打开切换账号的弹层
    pub(super) fn open_senders(&mut self, live_id: LiveId, room_id: u64) {
        let is_from_popover = matches!(self.overlay, Some(Overlay::Composer { .. }));
        self.flyout.close();
        self.overlay = Some(Overlay::Senders {
            live_id,
            room_id,
            is_from_popover,
        });
    }

    /// 直播间改用另一个账号发弹幕, 同一个直播间开在几个窗格里时一起改
    ///
    /// 字数上限和表情跟着账号变, 换了以后重新查询
    fn choose_sender(&mut self, room_id: u64, id: AccountId) {
        let sender = (!self.accounts.is_default(id)).then_some(id);
        for live in lives_mut(&mut self.panes, &mut self.popouts) {
            if live.is_room(room_id) {
                live.sender = sender;
            }
        }

        self.forget_account_limits(room_id);
        self.close_overlay();
        self.remember_settings();
    }

    /// 直播间选过的, 并且还能用的非默认账号
    pub(super) fn chosen_sender(&self, room_id: u64) -> Option<AccountId> {
        let id = self.lives().find(|live| live.is_room(room_id))?.sender?;
        let is_usable = self.accounts.account(id).is_some() && !self.accounts.needs_login(id);

        is_usable.then_some(id)
    }
}

/// 输入框最左边的头像, 点开切换账号
pub(super) fn button(window: &MainWindow, live_id: LiveId, account: &SavedAccount) -> El {
    let room_id = window
        .live(live_id)
        .and_then(|live| live.room.as_ref())
        .map_or(0, |room| room.id);

    pressable(rune::row(), button_key(live_id), "切换发弹幕的账号")
        .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
        .center()
        .radius(theme::ICON_BUTTON / 2.0)
        .hover_fill(theme::HOVER_FILL)
        .help(format!("发言账号：{}", account.name))
        .on_press(move |window: &mut MainWindow| window.open_senders(live_id, room_id))
        .child(window.picture(&account.name, &account.avatar_url, AVATAR))
}

/// 头像按钮的标识, 切换账号的弹层对齐它
fn button_key(live_id: LiveId) -> String {
    format!("composer/{live_id:?}/sender")
}

/// 切换账号的弹层: 所有能用的账号, 现在用的打勾
pub(super) fn view(
    window: &MainWindow,
    live_id: LiveId,
    room_id: u64,
    is_from_popover: bool,
) -> El {
    let current = window.sender(room_id).map(|account| account.id);
    let rows = window
        .accounts
        .list()
        .iter()
        .filter(|account| !window.accounts.needs_login(account.id))
        .map(|account| row_view(window, room_id, account, current == Some(account.id)));
    let content = col()
        .w(WIDTH)
        .gap(2.0)
        .child(
            text("用哪个账号发弹幕")
                .font(theme::TEXT_SMALL)
                .color(theme::MUTED)
                .px(10.0)
                .pb(4.0),
        )
        .children(rows);

    // 窄窗格的头像在输入弹层里, 打开这里时输入弹层已经关上, 改挂在发弹幕按钮上
    let anchor = if is_from_popover {
        composer::compose_button_key(live_id)
    } else {
        button_key(live_id)
    };

    popover(
        format!("senders/{live_id:?}"),
        anchor,
        Side::Top,
        Align::Start,
        content,
        MainWindow::close_overlay,
    )
    .hover_group_shared(pane::hover_group(live_id))
}

/// 一个账号, 点了以后用它在这个直播间发弹幕
fn row_view(window: &MainWindow, room_id: u64, account: &SavedAccount, is_current: bool) -> El {
    let id = account.id;
    let check = is_current.then(|| icon(&icons::CHECK, CHECK).color(theme::ACCENT));
    let badge = window
        .accounts
        .is_default(id)
        .then(|| text("默认").font(theme::TEXT_SMALL).color(theme::MUTED));

    list_item(format!("senders/{}", id.0), &account.name)
        .on_press(move |window: &mut MainWindow| window.choose_sender(room_id, id))
        .child(window.picture(&account.name, &account.avatar_url, LIST_AVATAR))
        .child(
            text(account.name.as_str())
                .font(theme::TEXT_STRONG)
                .color(theme::FOREGROUND)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .children(badge)
        .child(spacer())
        .children(check)
}
