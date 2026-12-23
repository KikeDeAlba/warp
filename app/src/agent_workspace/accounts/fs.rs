use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::agent_workspace::fs_util::ensure_private_dir;
use crate::agent_workspace::gaze::setup::SetupAgent;
use crate::agent_workspace::ids::AccountName;
use crate::agent_workspace::paths::WorkspacePaths;

/// Files that only a real Claude config folder has. `settings.json` alone is too common, so it
/// counts only together with a `projects/` folder.
const CLAUDE_MARKERS: &[&str] = &[".credentials.json", ".claude.json"];
const CODEX_MARKERS: &[&str] = &["auth.json"];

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
    #[error("the selected folder is a symbolic link; pick the real folder")]
    Symlink,
    #[error("the folder is a git repository, not an agent config folder")]
    GitRepository,
    #[error("the home folder cannot be imported")]
    HomeDirectory,
    #[error("the copy of the folder does not match the original; nothing was removed")]
    CopyMismatch,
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

pub const GLOBAL_AGENT_DIRS: [&str; 2] = [".claude", ".codex"];

pub fn global_links_into(account_dir: &Path, home: &Path) -> Vec<&'static str> {
    GLOBAL_AGENT_DIRS
        .into_iter()
        .filter(|name| symlink_points_into(&home.join(name), account_dir))
        .collect()
}

fn symlink_points_into(link: &Path, dir: &Path) -> bool {
    let is_symlink = fs::symlink_metadata(link).is_ok_and(|metadata| metadata.is_symlink());
    if !is_symlink {
        return false;
    }
    let Ok(raw) = fs::read_link(link) else {
        return false;
    };
    let target = match link.parent() {
        Some(parent) if raw.is_relative() => parent.join(raw),
        _ => raw,
    };
    let has_parent_dir = target
        .components()
        .any(|component| component == std::path::Component::ParentDir);
    if !has_parent_dir && target.starts_with(dir) {
        return true;
    }
    match (fs::canonicalize(&target), fs::canonicalize(dir)) {
        (Ok(target), Ok(dir)) => target.starts_with(dir),
        _ => false,
    }
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

fn is_real_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

fn is_agent_dir(dir: &Path, agent: SetupAgent) -> bool {
    match agent {
        SetupAgent::Claude => {
            CLAUDE_MARKERS
                .iter()
                .any(|marker| is_real_file(&dir.join(marker)))
                || (is_real_file(&dir.join("settings.json")) && is_real_dir(&dir.join("projects")))
        }
        SetupAgent::Codex => CODEX_MARKERS
            .iter()
            .any(|marker| is_real_file(&dir.join(marker))),
    }
}

/// What `source` holds, judged only by files a real account has. Symlinked markers and agent
/// folders do not count.
pub fn detect_import_kind(source: &Path) -> Option<ImportKind> {
    if SetupAgent::ALL.iter().any(|agent| {
        let dir = source.join(agent.account_subdir());
        is_real_dir(&dir) && is_agent_dir(&dir, *agent)
    }) {
        return Some(ImportKind::Account);
    }
    [SetupAgent::Codex, SetupAgent::Claude]
        .into_iter()
        .find(|agent| is_agent_dir(source, *agent))
        .map(ImportKind::Agent)
}

/// `path` with its longest existing prefix canonicalized and the rest appended unchanged.
pub fn canonicalize_existing_prefix(path: &Path) -> io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        match current.canonicalize() {
            Ok(real) => {
                return Ok(missing
                    .iter()
                    .rev()
                    .fold(real, |acc: PathBuf, part| acc.join(part)));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let (Some(parent), Some(name)) = (current.parent(), current.file_name()) else {
                    return Err(err);
                };
                missing.push(name.to_os_string());
                current = parent;
            }
            Err(err) => return Err(err),
        }
    }
}

/// Checks that `source` may be imported and returns its canonical path. `home` is the user's
/// home folder, which is never importable (nor any folder that contains it).
pub fn validate_import_source(
    paths: &WorkspacePaths,
    source: &Path,
    home: Option<&Path>,
) -> Result<(PathBuf, ImportKind), AccountFsError> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        return Err(AccountFsError::Symlink);
    }
    if !metadata.is_dir() {
        return Err(AccountFsError::NotADirectory);
    }
    let source = source.canonicalize()?;
    if let Some(home) = home {
        let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
        if home.starts_with(&source) {
            return Err(AccountFsError::HomeDirectory);
        }
    }
    let canonical_accounts = canonicalize_existing_prefix(&paths.accounts_dir())?;
    let canonical_root = canonicalize_existing_prefix(paths.root())?;
    if source.starts_with(&canonical_accounts)
        || canonical_accounts.starts_with(&source)
        || canonical_root.starts_with(&source)
    {
        return Err(AccountFsError::InsideAccounts);
    }
    if fs::symlink_metadata(source.join(".git")).is_ok() {
        return Err(AccountFsError::GitRepository);
    }
    let kind = detect_import_kind(&source).ok_or(AccountFsError::Unrecognized)?;
    Ok((source, kind))
}

/// Moves a real account or agent config folder into the accounts folder. Blocking: run it off
/// the main thread.
pub fn import_account(
    paths: &WorkspacePaths,
    source: &Path,
    name: &AccountName,
) -> Result<ImportKind, AccountFsError> {
    import_account_with_home(paths, source, name, dirs::home_dir().as_deref())
}

pub fn import_account_with_home(
    paths: &WorkspacePaths,
    source: &Path,
    name: &AccountName,
    home: Option<&Path>,
) -> Result<ImportKind, AccountFsError> {
    let (source, kind) = validate_import_source(paths, source, home)?;
    let accounts_dir = paths.accounts_dir();
    let account_dir = paths.account_dir(name);
    match kind {
        ImportKind::Account => {
            if account_dir.exists() {
                return Err(AccountFsError::AlreadyExists(name.clone()));
            }
            ensure_private_dir(&accounts_dir)?;
            move_dir(&source, &account_dir)?;
        }
        ImportKind::Agent(agent) => {
            let target = account_dir.join(agent.account_subdir());
            if target.exists() {
                return Err(AccountFsError::AgentDirExists(name.clone(), agent.as_arg()));
            }
            ensure_private_dir(&account_dir)?;
            move_dir(&source, &target)?;
        }
    }
    ensure_account_layout(&account_dir)?;
    Ok(kind)
}

fn is_cross_device(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(unix)]
    {
        err.raw_os_error() == Some(libc::EXDEV)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// Renames `source` to `target`; across file systems it copies, verifies the copy and only then
/// removes `source`.
pub fn move_dir(source: &Path, target: &Path) -> Result<(), AccountFsError> {
    match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device(&err) => copy_verify_remove(source, target),
        Err(err) => Err(err.into()),
    }
}

pub(crate) fn copy_verify_remove(source: &Path, target: &Path) -> Result<(), AccountFsError> {
    fs::create_dir(target)?;
    let copied = copy_contents(source, target).and_then(|()| trees_match(source, target));
    match copied {
        Ok(true) => {
            fs::remove_dir_all(source)?;
            Ok(())
        }
        Ok(false) => {
            let _ = fs::remove_dir_all(target);
            Err(AccountFsError::CopyMismatch)
        }
        Err(err) => {
            let _ = fs::remove_dir_all(target);
            Err(err.into())
        }
    }
}

fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir(target)?;
    copy_contents(source, target)
}

fn copy_contents(source: &Path, target: &Path) -> io::Result<()> {
    fs::set_permissions(target, fs::symlink_metadata(source)?.permissions())?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_tree(&from, &to)?;
        } else if file_type.is_symlink() {
            copy_symlink(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn copy_symlink(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "symbolic links cannot be copied on this platform",
    ))
}

fn trees_match(source: &Path, target: &Path) -> io::Result<bool> {
    let mut source_entries: Vec<_> = fs::read_dir(source)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<_>>()?;
    let mut target_entries: Vec<_> = fs::read_dir(target)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<_>>()?;
    source_entries.sort();
    target_entries.sort();
    if source_entries != target_entries {
        return Ok(false);
    }
    for name in source_entries {
        let from = source.join(&name);
        let to = target.join(&name);
        let from_type = fs::symlink_metadata(&from)?.file_type();
        let to_type = fs::symlink_metadata(&to)?.file_type();
        let same = if from_type.is_dir() {
            to_type.is_dir() && trees_match(&from, &to)?
        } else if from_type.is_symlink() {
            to_type.is_symlink() && fs::read_link(&from)? == fs::read_link(&to)?
        } else {
            to_type.is_file() && fs::read(&from)? == fs::read(&to)?
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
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
