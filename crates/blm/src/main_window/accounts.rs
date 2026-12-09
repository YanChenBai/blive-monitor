use std::path::PathBuf;

use blm_api::{Account, ApiError, Client, Credential};
use blm_ui::{ButtonKind, button, disabled, icon_button, icons, modal, theme};
use rune::{Cursor, El, Tx, col, icon, row, text};

use super::{MainWindow, Overlay};
use crate::accounts::{AccountId, SavedAccount};
use crate::background::{Message, Outbox};
use crate::login;
use crate::saved;

/// 账号弹窗内容的宽度
const WIDTH: f32 = 300.0;

/// 账号弹窗里头像的大小
const AVATAR: f32 = 32.0;

/// 登录窗口关闭后的结果
pub(crate) enum LoginResult {
    /// 没有登录就关掉了窗口
    Cancelled,

    /// 登录成功
    Succeeded {
        /// 账号的公开信息
        account: Account,

        /// 解析好的登录信息
        credential: Credential,

        /// 原样保存的 cookie
        cookie: String,
    },

    /// 出错了, 附带原因
    Failed(String),
}

impl MainWindow {
    /// 打开账号弹窗
    pub(super) fn open_accounts(&mut self) {
        self.flyout.close();
        self.rail.close();
        self.overlay = Some(Overlay::Accounts);
    }

    /// 打开登录窗口, 已经在登录时什么也不做
    pub(super) fn log_in(&mut self, tx: &mut Tx) {
        let Some(services) = &self.services else {
            return;
        };
        if self.login.is_some() {
            return;
        }

        let id = self.accounts.reserve();
        let directory = match saved::webview_directory(id) {
            Ok(directory) => directory,
            Err(error) => {
                tracing::error!("找不到网页数据目录：{error:#}");
                self.show_notice("打开登录窗口失败", tx);
                return;
            }
        };

        let outbox = services.background.outbox();
        self.login = Some(services.background.spawn(log_in(directory, id, outbox)));
    }

    /// 点账号: 需要重新登录时打开登录窗口, 否则设为默认
    pub(super) fn choose_account(&mut self, id: AccountId, tx: &mut Tx) {
        if self.accounts.needs_login(id) {
            self.log_in(tx);
            return;
        }

        if self.accounts.set_default(id) {
            self.use_default_account();
        }
    }

    /// 退出账号, 删除保存的登录信息
    pub(super) fn log_out(&mut self, id: AccountId) {
        if self.accounts.remove(id) {
            self.use_default_account();
        }
        self.forget(id);
        self.overlay = Some(Overlay::Accounts);
    }

    /// 处理登录窗口的结果
    pub(super) fn receive_login(&mut self, reserved: AccountId, result: LoginResult, tx: &mut Tx) {
        self.login = None;

        let (account, credential, cookie) = match result {
            LoginResult::Succeeded {
                account,
                credential,
                cookie,
            } => (account, credential, cookie),
            LoginResult::Cancelled => {
                self.forget(reserved);
                return;
            }
            LoginResult::Failed(reason) => {
                self.forget(reserved);
                self.show_notice(format!("登录失败：{reason}"), tx);
                return;
            }
        };

        let signed_in = self.accounts.sign_in(reserved, &account, credential);
        if let Some(saver) = &self.saver {
            saver.save_cookie(signed_in.id, cookie);
        }
        if let Some(unused) = signed_in.unused {
            self.forget(unused);
        }
        if signed_in.is_default_changed {
            self.use_default_account();
        }

        self.request_picture(&account.avatar_url);
        self.show_notice(format!("已登录：{}", account.name), tx);
    }

    /// 处理启动后检查登录的结果
    pub(super) fn receive_account_check(
        &mut self,
        id: AccountId,
        result: Result<Account, ApiError>,
    ) {
        match result {
            Ok(account) => {
                self.request_picture(&account.avatar_url);
                self.accounts.update_profile(id, &account);
            }
            Err(ApiError::NotLoggedIn) => {
                if self.accounts.mark_expired(id) {
                    self.use_default_account();
                }
            }
            // 网络不好时先当作没过期, 真的过期了取流时也只是变成游客
            Err(error) => tracing::warn!("检查账号 {} 的登录失败：{error}", id.0),
        }
    }

    /// 在后台检查每个账号的登录有没有过期, 顺便更新昵称和头像
    pub(super) fn check_accounts(&mut self) {
        let Some(services) = &self.services else {
            return;
        };

        let credentials: Vec<_> = self
            .accounts
            .credentials()
            .map(|(id, credential)| (id, credential.clone()))
            .collect();
        let outbox = services.background.outbox();
        self.account_check = Some(services.background.spawn(check(credentials, outbox)));
    }

    /// 取流和连接弹幕改用默认账号, 正在播放的直播重新获取地址
    ///
    /// 没登录时只能拿到最低的清晰度, 所以换账号后要立刻重新取流
    fn use_default_account(&mut self) {
        let Some(services) = &mut self.services else {
            return;
        };

        match Client::new(self.accounts.default_credential()) {
            Ok(client) => services.client = client,
            Err(error) => {
                tracing::error!("换账号失败：{error}");
                return;
            }
        }

        for live in self.panes.contents_mut() {
            live.switch_account(services);
        }
    }

    /// 在后台删除账号的 cookie 和网页数据
    fn forget(&self, id: AccountId) {
        if let Some(saver) = &self.saver {
            saver.forget(id);
        }
    }
}

/// 打开登录窗口, 等它关闭后查询账号信息, 把结果送回界面线程
async fn log_in(directory: PathBuf, id: AccountId, outbox: Outbox) {
    let result = wait_for_login(directory).await;

    outbox.send(Message::Login(id, result));
}

/// 等登录窗口关闭, 用拿到的 cookie 查询账号
async fn wait_for_login(directory: PathBuf) -> LoginResult {
    let waited = tokio::task::spawn_blocking(move || login::wait_for_login(&directory)).await;
    let cookie = match waited {
        Ok(Ok(Some(cookie))) => cookie,
        Ok(Ok(None)) => return LoginResult::Cancelled,
        Ok(Err(error)) => return LoginResult::Failed(format!("{error:#}")),
        Err(error) => return LoginResult::Failed(error.to_string()),
    };

    let account = async {
        let credential = Credential::parse(&cookie)?;
        let account = Client::new(Some(credential.clone()))?.me().await?;

        Ok::<_, ApiError>((account, credential))
    };
    match account.await {
        Ok((account, credential)) => LoginResult::Succeeded {
            account,
            credential,
            cookie,
        },
        Err(error) => LoginResult::Failed(error.to_string()),
    }
}

/// 依次检查每个账号
async fn check(credentials: Vec<(AccountId, Credential)>, outbox: Outbox) {
    for (id, credential) in credentials {
        let result = match Client::new(Some(credential)) {
            Ok(client) => client.me().await,
            Err(error) => Err(error),
        };
        outbox.send(Message::AccountChecked(id, result));
    }
}

/// 账号弹窗
pub(super) fn view(window: &MainWindow) -> El {
    let accounts = window.accounts.list();
    let hint = accounts.is_empty().then(|| {
        text("登录后能看更高的清晰度, 也能发弹幕")
            .font(theme::TEXT_SMALL)
            .color(theme::MUTED)
    });
    let rows = accounts.iter().map(|account| account_row(window, account));

    let is_logging_in = window.login.is_some();
    let label = if is_logging_in {
        "正在登录…"
    } else {
        "登录新账号"
    };
    let log_in =
        button("accounts/log-in", label, ButtonKind::Primary).on_press_tx(MainWindow::log_in);

    let content = col()
        .w(WIDTH)
        .gap(4.0)
        .children(hint)
        .children(rows)
        .child(disabled(log_in, is_logging_in).mt(8.0));

    modal("accounts", "账号", content, MainWindow::close_overlay)
}

/// 一个账号: 点击设为默认或重新登录, 右边是退出按钮
fn account_row(window: &MainWindow, account: &SavedAccount) -> El {
    let id = account.id;
    let name = account.name.as_str();
    let is_default = window.accounts.is_default(id);
    let needs_login = window.accounts.needs_login(id);

    let (status, color, action) = if needs_login {
        (Some("需要重新登录"), theme::DANGER, "重新登录")
    } else if is_default {
        (Some("默认"), theme::MUTED, "默认账号")
    } else {
        (None, theme::MUTED, "设为默认")
    };
    let status = status.map(|status| text(status).font(theme::TEXT_SMALL).color(color));
    let names = col()
        .min_w(0.0)
        .shrink()
        .child(
            text(name)
                .font(theme::TEXT)
                .color(theme::FOREGROUND)
                .truncate(),
        )
        .children(status);
    let check = is_default.then(|| icon(&icons::CHECK, theme::ICON).color(theme::FOREGROUND));

    let choose = row()
        .key(format!("accounts/{}", id.0))
        .role("button")
        .label(format!("{action}：{name}"))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(10.0)
        .px(8.0)
        .py(6.0)
        .radius(theme::RADIUS)
        .hover_fill(theme::HIGHLIGHT)
        .hover_motion(theme::HOVER, theme::HOVER)
        .on_press_tx(move |window: &mut MainWindow, tx: &mut Tx| window.choose_account(id, tx))
        .child(window.picture(name, &account.avatar_url, AVATAR))
        .child(names)
        .children(check);
    let log_out = icon_button(
        format!("accounts/{}/log-out", id.0),
        &icons::LOG_OUT,
        &format!("退出：{name}"),
    )
    .on_press(move |window: &mut MainWindow| {
        window.overlay = Some(Overlay::ConfirmLogOut(id));
    });

    row()
        .key(format!("accounts/{}/row", id.0))
        .items_center()
        .gap(4.0)
        .child(choose)
        .child(log_out)
}

/// 退出账号前的确认
pub(super) fn confirm_view(window: &MainWindow, id: AccountId) -> Option<El> {
    let account = window
        .accounts
        .list()
        .iter()
        .find(|account| account.id == id)?;

    let message = text(format!(
        "退出后会删除「{}」保存在本机的登录信息",
        account.name
    ))
    .font(theme::TEXT)
    .color(theme::MUTED);
    let cancel =
        button("log-out/cancel", "取消", ButtonKind::Secondary).on_press(MainWindow::open_accounts);
    let confirm = button("log-out/confirm", "退出", ButtonKind::Danger)
        .on_press(move |window: &mut MainWindow| window.log_out(id));
    let buttons = row().justify_end().gap(8.0).child(cancel).child(confirm);
    let content = col().gap(16.0).child(message).child(buttons);

    Some(modal(
        "log-out",
        "退出账号",
        content,
        MainWindow::close_overlay,
    ))
}
