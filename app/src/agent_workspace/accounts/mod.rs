use std::collections::HashMap;
use std::path::{Path, PathBuf};

use futures::future::join_all;
use settings::Setting as _;
use warp_errors::report_if_error;
use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use self::fs::{AccountFsError, ImportKind};
use super::gaze::GazeClient;
use super::gaze::setup::{SetupAgent, setup, setup_status};
use super::ids::{AccountName, InvalidName};
use super::paths::WorkspacePaths;
use super::session::AgentWorkspaceModel;
use super::settings::{AgentWorkspaceSettings, parse_default_account};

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
    /// A background import started by [`AccountStore::import`] finished.
    ImportFinished {
        name: AccountName,
        result: Result<ImportKind, String>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error(transparent)]
    InvalidName(#[from] InvalidName),
    #[error("account {name} is used by {count} open tab(s)")]
    InUse { name: AccountName, count: usize },
    #[error("the Warp home folder is not available")]
    NoWorkspaceDir,
    #[error(transparent)]
    Fs(#[from] AccountFsError),
}

#[derive(Default)]
pub struct AccountStore {
    paths: Option<WorkspacePaths>,
    accounts: Vec<Account>,
    setup: HashMap<AccountName, SetupStatus>,
    loaded: bool,
}

impl AccountStore {
    pub fn new() -> Self {
        Self::with_paths(WorkspacePaths::from_app())
    }

    pub fn with_paths(paths: Option<WorkspacePaths>) -> Self {
        Self {
            paths,
            ..Default::default()
        }
    }

    pub fn paths(&self) -> Option<&WorkspacePaths> {
        self.paths.as_ref()
    }

    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    pub fn get(&self, name: &AccountName) -> Option<&Account> {
        self.accounts.iter().find(|account| &account.name == name)
    }

    pub fn ensure_loaded(&mut self, ctx: &mut ModelContext<Self>) {
        if !self.loaded {
            self.reload(ctx);
        }
    }

    pub fn reload(&mut self, ctx: &mut ModelContext<Self>) {
        self.loaded = true;
        let entries = match &self.paths {
            Some(paths) => fs::list_accounts(paths).unwrap_or_else(|err| {
                log::warn!("Failed to list agent workspace accounts: {err}");
                Vec::new()
            }),
            None => Vec::new(),
        };
        self.setup
            .retain(|name, _| entries.iter().any(|entry| &entry.name == name));
        self.accounts = entries
            .into_iter()
            .map(|entry| Account {
                setup: self.setup.get(&entry.name).cloned().unwrap_or_default(),
                name: entry.name,
                dir: entry.dir,
                has_claude: entry.has_claude,
                has_codex: entry.has_codex,
            })
            .collect();
        ctx.emit(AccountStoreEvent::AccountsChanged);
        ctx.notify();
    }

    pub fn default_account(&self, ctx: &AppContext) -> Option<AccountName> {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return None;
        }
        parse_default_account(AgentWorkspaceSettings::as_ref(ctx).default_account.value())
    }

    pub fn set_default_account(
        &mut self,
        account: Option<AccountName>,
        ctx: &mut ModelContext<Self>,
    ) {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return;
        }
        let value = account.map(String::from).unwrap_or_default();
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.default_account.set_value(value, ctx));
        });
        ctx.notify();
    }

    pub fn sessions_using(&self, account: &AccountName, ctx: &AppContext) -> usize {
        if !ctx.has_singleton_model::<AgentWorkspaceModel>() {
            return 0;
        }
        AgentWorkspaceModel::as_ref(ctx).sessions_using_account(account)
    }

    pub fn create(
        &mut self,
        name: &str,
        ctx: &mut ModelContext<Self>,
    ) -> Result<AccountName, AccountError> {
        let name = AccountName::new(name.trim())?;
        let paths = self.paths.clone().ok_or(AccountError::NoWorkspaceDir)?;
        fs::create_account(&paths, &name)?;
        self.reload(ctx);
        self.run_setup(name.clone(), ctx);
        Ok(name)
    }

    /// Validates the name and moves `source` into the accounts folder on a background thread.
    /// The outcome arrives as [`AccountStoreEvent::ImportFinished`].
    pub fn import(
        &mut self,
        source: &Path,
        name: &str,
        ctx: &mut ModelContext<Self>,
    ) -> Result<AccountName, AccountError> {
        let name = AccountName::new(name.trim())?;
        let paths = self.paths.clone().ok_or(AccountError::NoWorkspaceDir)?;
        let source = source.to_path_buf();
        let target = name.clone();
        let returned = name.clone();
        ctx.spawn(
            async move { fs::import_account(&paths, &source, &target) },
            move |store, result, ctx| {
                let result = result.map_err(|err| err.to_string());
                if result.is_ok() {
                    store.reload(ctx);
                    store.run_setup(name.clone(), ctx);
                }
                ctx.emit(AccountStoreEvent::ImportFinished { name, result });
            },
        );
        Ok(returned)
    }

    pub fn rename(
        &mut self,
        from: &AccountName,
        to: &str,
        ctx: &mut ModelContext<Self>,
    ) -> Result<AccountName, AccountError> {
        let to = AccountName::new(to.trim())?;
        self.ensure_unused(from, ctx)?;
        let paths = self.paths.clone().ok_or(AccountError::NoWorkspaceDir)?;
        fs::rename_account(&paths, from, &to)?;
        if let Some(status) = self.setup.remove(from) {
            self.setup.insert(to.clone(), status);
        }
        if self.default_account(ctx).as_ref() == Some(from) {
            self.set_default_account(Some(to.clone()), ctx);
        }
        self.reload(ctx);
        Ok(to)
    }

    pub fn trash(
        &mut self,
        name: &AccountName,
        ctx: &mut ModelContext<Self>,
    ) -> Result<PathBuf, AccountError> {
        self.ensure_unused(name, ctx)?;
        let paths = self.paths.clone().ok_or(AccountError::NoWorkspaceDir)?;
        let timestamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let trashed = fs::trash_account(&paths, name, &timestamp)?;
        self.setup.remove(name);
        if self.default_account(ctx).as_ref() == Some(name) {
            self.set_default_account(None, ctx);
        }
        self.reload(ctx);
        Ok(trashed)
    }

    pub fn retry_setup(&mut self, name: &AccountName, ctx: &mut ModelContext<Self>) {
        if self.get(name).is_some() {
            self.run_setup(name.clone(), ctx);
        }
    }

    fn ensure_unused(&self, name: &AccountName, ctx: &AppContext) -> Result<(), AccountError> {
        match self.sessions_using(name, ctx) {
            0 => Ok(()),
            count => Err(AccountError::InUse {
                name: name.clone(),
                count,
            }),
        }
    }

    fn set_setup_status(
        &mut self,
        name: &AccountName,
        status: SetupStatus,
        ctx: &mut ModelContext<Self>,
    ) {
        if let Some(account) = self.accounts.iter_mut().find(|a| &a.name == name) {
            account.setup = status.clone();
        }
        self.setup.insert(name.clone(), status);
        ctx.notify();
    }

    fn run_setup(&mut self, name: AccountName, ctx: &mut ModelContext<Self>) {
        let Some(dir) = self.get(&name).map(|account| account.dir.clone()) else {
            return;
        };
        if !ctx.has_singleton_model::<GazeClient>() {
            self.set_setup_status(&name, SetupStatus::GazeMissing, ctx);
            return;
        }
        self.set_setup_status(&name, SetupStatus::Running, ctx);
        let client = GazeClient::as_ref(ctx).clone();
        let runs: Vec<_> = SetupAgent::ALL
            .into_iter()
            .map(|agent| {
                let future = setup(&client, agent, &dir.join(agent.account_subdir()), ctx);
                async move { (agent, future.await) }
            })
            .collect();
        ctx.spawn(join_all(runs), move |store, results, ctx| {
            let status = setup_status(&results);
            if let SetupStatus::Failed(_) = &status {
                log::warn!("gaze setup failed for an agent workspace account");
            }
            if store.get(&name).is_some() {
                store.set_setup_status(&name, status, ctx);
            }
        });
    }
}

impl Entity for AccountStore {
    type Event = AccountStoreEvent;
}

impl SingletonEntity for AccountStore {}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
