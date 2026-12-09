use std::collections::{HashMap, HashSet};
use std::fmt;

use blm_api::{Account, Credential};
use serde::{Deserialize, Serialize};

/// 本机给账号分的编号, 给密文和网页数据目录命名, 这样文件名里没有 B 站的用户 ID
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct AccountId(pub(crate) u32);

/// 保存下来的账号信息, cookie 另外加密保存
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedAccount {
    /// 本机编号
    pub(crate) id: AccountId,

    /// B 站的用户 ID, 用来发现重复登录的同一个账号
    pub(crate) user_id: u64,

    /// 昵称
    pub(crate) name: String,

    /// 头像地址
    pub(crate) avatar_url: String,
}

impl fmt::Debug for SavedAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // 用户 ID 和昵称都不能进日志
        formatter
            .debug_struct("SavedAccount")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// 所有账号和默认账号
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SavedAccounts {
    /// 按登录的先后排列
    pub(crate) accounts: Vec<SavedAccount>,

    /// 取流, 连接弹幕和发弹幕默认用的账号
    pub(crate) default: Option<AccountId>,

    /// 下一个账号的编号, 退出的账号的编号不再使用
    pub(crate) next_id: u32,
}

/// 登录成功后的结果
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SignIn {
    /// 账号的编号, 重复登录同一个账号时是原来的编号
    pub(crate) id: AccountId,

    /// 登录前预留但没有用上的编号, 它的网页数据要删掉
    pub(crate) unused: Option<AccountId>,

    /// 默认账号的登录信息是否变了
    pub(crate) is_default_changed: bool,
}

/// 账号和它们的登录信息
#[derive(Default)]
pub(crate) struct Accounts {
    /// 要保存的部分
    saved: SavedAccounts,

    /// 解密后的登录信息, 读取失败的账号没有
    credentials: HashMap<AccountId, Credential>,

    /// B 站说登录已过期的账号
    expired: HashSet<AccountId>,
}

impl Accounts {
    /// 用保存的账号和解密出来的登录信息创建
    pub(crate) fn new(saved: SavedAccounts, credentials: Vec<(AccountId, Credential)>) -> Self {
        Self {
            saved,
            credentials: credentials.into_iter().collect(),
            expired: HashSet::new(),
        }
    }

    /// 要保存的部分
    pub(crate) fn saved(&self) -> &SavedAccounts {
        &self.saved
    }

    /// 所有账号, 按登录的先后排列
    pub(crate) fn list(&self) -> &[SavedAccount] {
        &self.saved.accounts
    }

    /// 默认账号的信息
    pub(crate) fn default_account(&self) -> Option<&SavedAccount> {
        let id = self.saved.default?;

        self.saved.accounts.iter().find(|account| account.id == id)
    }

    /// 是不是默认账号
    pub(crate) fn is_default(&self, id: AccountId) -> bool {
        self.saved.default == Some(id)
    }

    /// 是否需要重新登录: 登录已过期, 或者保存的登录信息读不出来
    pub(crate) fn needs_login(&self, id: AccountId) -> bool {
        self.expired.contains(&id) || !self.credentials.contains_key(&id)
    }

    /// 默认账号的登录信息, 需要重新登录时为空, 这时以游客身份访问
    pub(crate) fn default_credential(&self) -> Option<Credential> {
        self.credential(self.saved.default?)
    }

    /// 一个账号的信息, 已经退出时为空
    pub(crate) fn account(&self, id: AccountId) -> Option<&SavedAccount> {
        self.saved.accounts.iter().find(|account| account.id == id)
    }

    /// 一个账号可以用的登录信息, 需要重新登录时为空
    pub(crate) fn credential(&self, id: AccountId) -> Option<Credential> {
        if self.expired.contains(&id) {
            return None;
        }

        self.credentials.get(&id).cloned()
    }

    /// 有登录信息的账号, 启动后用来检查是否过期
    pub(crate) fn credentials(&self) -> impl Iterator<Item = (AccountId, &Credential)> {
        self.credentials
            .iter()
            .map(|(id, credential)| (*id, credential))
    }

    /// 为下一次登录预留编号, 登录窗口的网页数据放在这个编号下
    pub(crate) fn reserve(&mut self) -> AccountId {
        let id = AccountId(self.saved.next_id);
        self.saved.next_id += 1;

        id
    }

    /// 记下登录成功的账号
    ///
    /// 已经登录过同一个账号时更新原来的, 没有默认账号时设为默认
    pub(crate) fn sign_in(
        &mut self,
        reserved: AccountId,
        account: &Account,
        credential: Credential,
    ) -> SignIn {
        let existing = self
            .saved
            .accounts
            .iter_mut()
            .find(|saved| saved.user_id == account.id);
        let (id, unused) = match existing {
            Some(saved) => {
                saved.name.clone_from(&account.name);
                saved.avatar_url.clone_from(&account.avatar_url);
                (saved.id, Some(reserved))
            }
            None => {
                self.saved.accounts.push(SavedAccount {
                    id: reserved,
                    user_id: account.id,
                    name: account.name.clone(),
                    avatar_url: account.avatar_url.clone(),
                });
                (reserved, None)
            }
        };

        self.credentials.insert(id, credential);
        self.expired.remove(&id);
        let default = *self.saved.default.get_or_insert(id);

        SignIn {
            id,
            unused,
            is_default_changed: default == id,
        }
    }

    /// 设为默认账号, 本来就是时返回 `false`
    pub(crate) fn set_default(&mut self, id: AccountId) -> bool {
        let exists = self.saved.accounts.iter().any(|account| account.id == id);
        if !exists || self.is_default(id) {
            return false;
        }

        self.saved.default = Some(id);

        true
    }

    /// 移除账号, 移除的是默认账号时改用最早登录的那个
    ///
    /// 默认账号变了时返回 `true`
    pub(crate) fn remove(&mut self, id: AccountId) -> bool {
        self.saved.accounts.retain(|account| account.id != id);
        self.credentials.remove(&id);
        self.expired.remove(&id);

        if !self.is_default(id) {
            return false;
        }

        self.saved.default = self.saved.accounts.first().map(|account| account.id);

        true
    }

    /// 检查登录后更新昵称和头像
    pub(crate) fn update_profile(&mut self, id: AccountId, account: &Account) {
        let Some(saved) = self.saved.accounts.iter_mut().find(|saved| saved.id == id) else {
            return;
        };

        saved.name.clone_from(&account.name);
        saved.avatar_url.clone_from(&account.avatar_url);
    }

    /// 标记登录已过期, 是默认账号时返回 `true`
    pub(crate) fn mark_expired(&mut self, id: AccountId) -> bool {
        self.expired.insert(id);

        self.is_default(id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 测试用的账号信息, 用户 ID 是编出来的
    pub(crate) fn account(user_id: u64, name: &str) -> Account {
        Account {
            id: user_id,
            name: name.to_owned(),
            avatar_url: String::new(),
        }
    }

    /// 测试用的 cookie, 值都是编出来的
    pub(crate) fn credential(user_id: u64) -> Credential {
        Credential::parse(&format!("SESSDATA=a; bili_jct=b; DedeUserID={user_id}")).unwrap()
    }

    /// 登录一个账号, 返回结果
    fn sign_in(accounts: &mut Accounts, user_id: u64, name: &str) -> SignIn {
        let reserved = accounts.reserve();

        accounts.sign_in(reserved, &account(user_id, name), credential(user_id))
    }

    #[test]
    fn first_account_becomes_the_default() {
        let mut accounts = Accounts::default();
        let signed_in = sign_in(&mut accounts, 1, "甲");
        assert_eq!(accounts.saved().default, Some(signed_in.id));
    }

    #[test]
    fn second_account_does_not_replace_the_default() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        let second = sign_in(&mut accounts, 2, "乙");
        assert_eq!(
            (accounts.saved().default, second.is_default_changed),
            (Some(first.id), false)
        );
    }

    /// 同一个账号再登录一次只更新原来的, 预留的编号交回去删掉
    #[test]
    fn signing_in_again_updates_the_same_account() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        let again = sign_in(&mut accounts, 1, "改名");
        assert_eq!(
            (again.id, again.unused.is_some(), accounts.list().len()),
            (first.id, true, 1)
        );
        assert_eq!(accounts.list()[0].name, "改名");
    }

    #[test]
    fn signing_in_again_clears_the_expired_mark() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        accounts.mark_expired(first.id);
        sign_in(&mut accounts, 1, "甲");
        assert!(!accounts.needs_login(first.id));
    }

    #[test]
    fn expired_default_account_is_used_as_a_guest() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        accounts.mark_expired(first.id);
        assert!(accounts.default_credential().is_none());
    }

    /// 移除默认账号后改用剩下最早登录的
    #[test]
    fn removing_the_default_picks_the_earliest_remaining() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        let second = sign_in(&mut accounts, 2, "乙");
        sign_in(&mut accounts, 3, "丙");
        let is_changed = accounts.remove(first.id);
        assert_eq!(
            (is_changed, accounts.saved().default),
            (true, Some(second.id))
        );
    }

    #[test]
    fn removing_the_last_account_leaves_no_default() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        accounts.remove(first.id);
        assert_eq!(accounts.saved().default, None);
    }

    /// 退出的账号的编号不再使用, 避免用到还没删干净的网页数据
    #[test]
    fn removed_ids_are_not_reused() {
        let mut accounts = Accounts::default();
        let first = sign_in(&mut accounts, 1, "甲");
        accounts.remove(first.id);
        assert_ne!(accounts.reserve(), first.id);
    }

    #[test]
    fn account_without_a_credential_needs_login() {
        let saved = SavedAccounts {
            accounts: vec![SavedAccount {
                id: AccountId(0),
                user_id: 1,
                name: "甲".to_owned(),
                avatar_url: String::new(),
            }],
            default: Some(AccountId(0)),
            next_id: 1,
        };
        let accounts = Accounts::new(saved, Vec::new());
        assert!(accounts.needs_login(AccountId(0)));
    }

    #[test]
    fn debug_output_hides_the_user() {
        let saved = SavedAccount {
            id: AccountId(0),
            user_id: 123_456,
            name: "甲".to_owned(),
            avatar_url: String::new(),
        };
        let output = format!("{saved:?}");
        assert!(!output.contains("123456") && !output.contains('甲'));
    }
}
