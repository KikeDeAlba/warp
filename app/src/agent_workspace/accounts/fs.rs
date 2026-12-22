use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::agent_workspace::fs_util::ensure_private_dir;
use crate::agent_workspace::gaze::setup::SetupAgent;
use crate::agent_workspace::ids::AccountName;
use crate::agent_workspace::paths::WorkspacePaths;

const CLAUDE_MARKERS: &[&str] = &[
    ".claude.json",
    ".credentials.json",
    "settings.json",
    "projects",
    "CLAUDE.md",
];
const CODEX_MARKERS: &[&str] = &["config.toml", "auth.json", "AGENTS.md"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountEntry {
    pub name: AccountName,
    pub dir: PathBuf,
    pub has_claude: bool,
    pub has_codex: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    Account,
    Agent(SetupAgent),
}

#[derive(Debug, thiserror::Error)]
pub enum AccountFsError {
    #[error("an account named {0} already exists")]
    AlreadyExists(AccountName),
    #[error("account {0} already has a {1} folder")]
    AgentDirExists(AccountName, &'static str),
    #[error("account {0} does not exist")]
    NotFound(AccountName),
    #[error("the selected path is not a folder")]
    NotADirectory,
    #[error("the folder is already inside the accounts folder")]
    InsideAccounts,
    #[error("the folder is not an account, a Claude config folder or a Codex home")]
    Unrecognized,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn list_accounts(paths: &WorkspacePaths) -> io::Result<Vec<AccountEntry>> {
    let entries = match fs::read_dir(paths.accounts_dir()) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut accounts = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let Some(name) = entry
            .file_name()
            .to_str()
            .and_then(|name| AccountName::new(name).ok())
        else {
            continue;
        };
        let dir = entry.path();
        accounts.push(AccountEntry {
            has_claude: dir.join(SetupAgent::Claude.account_subdir()).is_dir(),
            has_codex: dir.join(SetupAgent::Codex.account_subdir()).is_dir(),
            name,
            dir,
        });
    }
    accounts.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(accounts)
}

pub fn create_account(
    paths: &WorkspacePaths,
    name: &AccountName,
) -> Result<PathBuf, AccountFsError> {
    let dir = paths.account_dir(name);
    if dir.exists() {
        return Err(AccountFsError::AlreadyExists(name.clone()));
    }
    ensure_private_dir(&paths.accounts_dir())?;
    ensure_account_layout(&dir)?;
    Ok(dir)
}

pub fn rename_account(
    paths: &WorkspacePaths,
    from: &AccountName,
    to: &AccountName,
) -> Result<PathBuf, AccountFsError> {
    let source = paths.account_dir(from);
    if !source.is_dir() {
        return Err(AccountFsError::NotFound(from.clone()));
    }
    let target = paths.account_dir(to);
    if target.exists() {
        return Err(AccountFsError::AlreadyExists(to.clone()));
    }
    fs::rename(&source, &target)?;
    Ok(target)
}

pub fn trash_account(
    paths: &WorkspacePaths,
    name: &AccountName,
    timestamp: &str,
) -> Result<PathBuf, AccountFsError> {
    let source = paths.account_dir(name);
    if !source.is_dir() {
        return Err(AccountFsError::NotFound(name.clone()));
    }
    let trash = paths.accounts_trash_dir();
    ensure_private_dir(&trash)?;
    let base = format!("{name}-{timestamp}");
    let mut target = trash.join(&base);
    let mut suffix = 2;
    while target.exists() {
        target = trash.join(format!("{base}-{suffix}"));
        suffix += 1;
    }
    fs::rename(&source, &target)?;
    Ok(target)
}

pub fn detect_import_kind(source: &Path) -> Option<ImportKind> {
    let has = |name: &str| source.join(name).exists();
    if SetupAgent::ALL
        .iter()
        .any(|agent| source.join(agent.account_subdir()).is_dir())
    {
        return Some(ImportKind::Account);
    }
    if CODEX_MARKERS.iter().any(|marker| has(marker)) {
        return Some(ImportKind::Agent(SetupAgent::Codex));
    }
    if CLAUDE_MARKERS.iter().any(|marker| has(marker)) {
        return Some(ImportKind::Agent(SetupAgent::Claude));
    }
    None
}

pub fn import_account(
    paths: &WorkspacePaths,
    source: &Path,
    name: &AccountName,
) -> Result<ImportKind, AccountFsError> {
    if !source.is_dir() {
        return Err(AccountFsError::NotADirectory);
    }
    let source = source.canonicalize()?;
    let accounts_dir = paths.accounts_dir();
    let canonical_accounts = accounts_dir
        .canonicalize()
        .unwrap_or_else(|_| accounts_dir.clone());
    if source.starts_with(&canonical_accounts) || canonical_accounts.starts_with(&source) {
        return Err(AccountFsError::InsideAccounts);
    }
    let kind = detect_import_kind(&source).ok_or(AccountFsError::Unrecognized)?;
    let account_dir = paths.account_dir(name);
    match kind {
        ImportKind::Account => {
            if account_dir.exists() {
                return Err(AccountFsError::AlreadyExists(name.clone()));
            }
            ensure_private_dir(&accounts_dir)?;
            fs::rename(&source, &account_dir)?;
        }
        ImportKind::Agent(agent) => {
            let target = account_dir.join(agent.account_subdir());
            if target.exists() {
                return Err(AccountFsError::AgentDirExists(
                    name.clone(),
                    agent.as_arg(),
                ));
            }
            ensure_private_dir(&account_dir)?;
            fs::rename(&source, &target)?;
        }
    }
    ensure_account_layout(&account_dir)?;
    Ok(kind)
}

fn ensure_account_layout(dir: &Path) -> io::Result<()> {
    ensure_private_dir(dir)?;
    for agent in SetupAgent::ALL {
        ensure_private_dir(&dir.join(agent.account_subdir()))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "fs_tests.rs"]
mod tests;
