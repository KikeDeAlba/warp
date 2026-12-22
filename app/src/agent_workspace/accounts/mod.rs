use std::path::PathBuf;

use warpui::{Entity, ModelContext, SingletonEntity};

use super::ids::AccountName;

pub mod fs;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: AccountName,
    pub dir: PathBuf,
    pub has_claude: bool,
    pub has_codex: bool,
    pub setup: SetupStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SetupStatus {
    #[default]
    Unknown,
    Running,
    Done,
    Failed(String),
    GazeMissing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountStoreEvent {
    AccountsChanged,
}

/// Accounts found under `accounts/`.
#[derive(Default)]
pub struct AccountStore {
    accounts: Vec<Account>,
}

impl AccountStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    pub fn get(&self, name: &AccountName) -> Option<&Account> {
        self.accounts.iter().find(|account| &account.name == name)
    }

    pub fn reload(&mut self, ctx: &mut ModelContext<Self>) {
        ctx.emit(AccountStoreEvent::AccountsChanged);
    }
}

impl Entity for AccountStore {
    type Event = AccountStoreEvent;
}

impl SingletonEntity for AccountStore {}
