use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Serialize;

use super::managed_block::apply_managed_block;
use super::render::{RenderAgent, render_for_agent, substitute_placeholders};
use super::targets::RulesDestination;
use crate::agent_workspace::fs_util::{ensure_within_account, is_atomic_temp_file, write_atomic};

/// Mode for a rules file Warp creates.
const NEW_FILE_MODE: u32 = 0o644;

pub const RULES_TEMPLATE: &str = "# Rules

General rules for every coding agent. Warp writes this file into each agent CLI's user-level
rules file, inside a block it manages and keeps up to date.

- Write commit messages in English.

::: agent claude
Only Claude Code sees this block.
:::

::: agent !gemini
Every agent except Gemini and Antigravity sees this block.
:::
";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum TargetOutcome {
    Written,
    Unchanged,
    Skipped(String),
    /// The destination resolves to the same file as an earlier destination.
    SameFileAs(PathBuf),
    Failed(String),
}

impl TargetOutcome {
    pub fn is_failure(&self) -> bool {
        matches!(self, TargetOutcome::Failed(_))
    }

    pub fn summary(&self) -> String {
        match self {
            TargetOutcome::Written => "Written".to_owned(),
            TargetOutcome::Unchanged => "Up to date".to_owned(),
            TargetOutcome::Skipped(reason) => format!("Skipped: {reason}"),
            TargetOutcome::SameFileAs(path) => format!("Same file as {}", display_path(path)),
            TargetOutcome::Failed(reason) => format!("Failed: {reason}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TargetResult {
    pub path: PathBuf,
    #[serde(serialize_with = "serialize_agent")]
    pub agent: RenderAgent,
    pub scope: String,
    pub outcome: TargetOutcome,
    pub warnings: Vec<String>,
}

fn serialize_agent<S: serde::Serializer>(agent: &RenderAgent, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(agent.names()[0])
}

/// Renders `source` for each destination and writes its managed block. Destinations that resolve
/// to the same file (symlinks) are written once.
pub fn sync_rules(source: &str, destinations: &[RulesDestination]) -> Vec<TargetResult> {
    let mut written: HashMap<PathBuf, PathBuf> = HashMap::new();
    destinations
        .iter()
        .map(|destination| {
            let (outcome, warnings) = sync_destination(source, destination, &mut written);
            TargetResult {
                path: destination.path.clone(),
                agent: destination.agent,
                scope: destination.scope.label(),
                outcome,
                warnings,
            }
        })
        .collect()
}

fn sync_destination(
    source: &str,
    destination: &RulesDestination,
    written: &mut HashMap<PathBuf, PathBuf>,
) -> (TargetOutcome, Vec<String>) {
    let Some(parent) = destination.path.parent() else {
        return (
            TargetOutcome::Failed("invalid destination path".to_owned()),
            Vec::new(),
        );
    };
    if let Some(account_dir) = &destination.account_dir
        && let Err(err) = ensure_within_account(account_dir, &destination.path)
    {
        return (TargetOutcome::Failed(err.to_string()), Vec::new());
    }
    if !parent.exists() {
        if !destination.scope.creates_parent() {
            return (
                TargetOutcome::Skipped(format!("{} does not exist", display_path(parent))),
                Vec::new(),
            );
        }
        if let Err(err) = fs::create_dir_all(parent) {
            return (TargetOutcome::Failed(err.to_string()), Vec::new());
        }
    }
    let real_path = match resolve_real_path(&destination.path) {
        Ok(path) => path,
        Err(err) => return (TargetOutcome::Failed(err.to_string()), Vec::new()),
    };
    if let Some(first) = written.get(&real_path) {
        return (TargetOutcome::SameFileAs(first.clone()), Vec::new());
    }
    written.insert(real_path.clone(), destination.path.clone());

    let rendered = render_for_agent(source, destination.agent);
    match write_managed_block(&real_path, &rendered) {
        Ok((changed, warnings)) => (
            if changed {
                TargetOutcome::Written
            } else {
                TargetOutcome::Unchanged
            },
            warnings,
        ),
        Err(err) => (TargetOutcome::Failed(err.to_string()), Vec::new()),
    }
}

pub fn preview_managed_block(
    source: &str,
    agent: RenderAgent,
    max_parallel_subagents: u32,
) -> Result<String, String> {
    let rendered = render_for_agent(
        &substitute_placeholders(source, max_parallel_subagents),
        agent,
    );
    apply_managed_block(None, &rendered)
        .map(|outcome| outcome.content)
        .map_err(|err| err.to_string())
}

pub fn rules_source_target(path: &Path) -> PathBuf {
    let is_link = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if !is_link {
        return path.to_path_buf();
    }
    if let Ok(target) = fs::canonicalize(path) {
        return target;
    }
    match fs::read_link(path) {
        Ok(link) if link.is_absolute() => link,
        Ok(link) => path
            .parent()
            .map(|parent| parent.join(&link))
            .unwrap_or(link),
        Err(_) => path.to_path_buf(),
    }
}

pub fn rules_source_changed_on_disk(path: &Path, saved: Option<&str>) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => saved != Some(text.as_str()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => saved.is_some(),
        Err(_) => true,
    }
}

pub fn save_rules_source(path: &Path, source: &str) -> io::Result<()> {
    let target = rules_source_target(path);
    let path = target.as_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mode = match fs::metadata(path) {
        Ok(metadata) => file_mode(&metadata),
        Err(_) => NEW_FILE_MODE,
    };
    write_atomic(path, source.as_bytes(), mode)
}

/// Writes the block into `path`, keeping the previous content as a backup (see
/// [`write_backup`]). Returns whether the file changed and the block warnings. A file with an
/// unterminated block or rendered rules that contain a marker are left untouched.
pub fn write_managed_block(path: &Path, rendered: &str) -> io::Result<(bool, Vec<String>)> {
    let existing = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let outcome = apply_managed_block(existing.as_deref(), rendered)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let warnings = outcome.warnings.iter().map(ToString::to_string).collect();
    if !outcome.changed {
        return Ok((false, warnings));
    }
    let mode = match fs::metadata(path) {
        Ok(metadata) => file_mode(&metadata),
        Err(_) => NEW_FILE_MODE,
    };
    if let Some(existing) = &existing {
        write_backup(path, existing.as_bytes(), mode)?;
    }
    write_atomic(path, outcome.content.as_bytes(), mode)?;
    Ok((true, warnings))
}

/// The `chrono` format of the `<timestamp>` in `<file>.backup-<timestamp>`.
const BACKUP_STAMP_FORMAT: &str = "%Y%m%dT%H%M%S%.3f";

/// How many `<file>.backup-<timestamp>` copies are kept.
pub const MAX_TIMESTAMPED_BACKUPS: usize = 5;

/// Stores `previous` as `<file>.backup`. When that backup already holds different content it is
/// never replaced: `previous` goes to `<file>.backup-<timestamp>` instead and only the newest
/// [`MAX_TIMESTAMPED_BACKUPS`] of those are kept.
pub fn write_backup(path: &Path, previous: &[u8], mode: u32) -> io::Result<()> {
    let plain = backup_path(path);
    match fs::read(&plain) {
        Ok(bytes) if bytes == previous => return Ok(()),
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return write_atomic(&plain, previous, mode);
        }
        Err(err) => return Err(err),
    }
    let stamp = chrono::Local::now().format(BACKUP_STAMP_FORMAT).to_string();
    let mut stamped = timestamped_backup_path(path, &stamp);
    let mut counter = 1;
    while fs::symlink_metadata(&stamped).is_ok() {
        stamped = timestamped_backup_path(path, &format!("{stamp}-{counter}"));
        counter += 1;
    }
    write_atomic(&stamped, previous, mode)?;
    prune_timestamped_backups(path)
}

fn timestamped_backup_path(path: &Path, stamp: &str) -> PathBuf {
    let mut name = backup_path(path)
        .file_name()
        .unwrap_or_default()
        .to_os_string();
    name.push(format!("-{stamp}"));
    path.with_file_name(name)
}

/// The `<file>.backup-<timestamp>` siblings of `path`, oldest first.
pub fn timestamped_backups(path: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(parent) = path.parent() else {
        return Ok(Vec::new());
    };
    let mut prefix = backup_path(path)
        .file_name()
        .unwrap_or_default()
        .to_os_string();
    prefix.push("-");
    let prefix = prefix.to_string_lossy().into_owned();
    let mut backups: Vec<PathBuf> = fs::read_dir(parent)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix(&prefix).is_some_and(is_backup_stamp) && !is_atomic_temp_file(&name)
        })
        .map(|entry| entry.path())
        .collect();
    backups.sort();
    Ok(backups)
}

/// Whether `suffix` is a stamp [`write_backup`] generates: [`BACKUP_STAMP_FORMAT`]
/// (`YYYYMMDDTHHMMSS.mmm`), optionally followed by `-<counter>`.
fn is_backup_stamp(suffix: &str) -> bool {
    let (stamp, counter) = match suffix.split_once('-') {
        Some((stamp, counter)) => (stamp, Some(counter)),
        None => (suffix, None),
    };
    let bytes = stamp.as_bytes();
    let stamp_ok = bytes.len() == 19
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 => *byte == b'T',
            15 => *byte == b'.',
            _ => byte.is_ascii_digit(),
        });
    let counter_ok = counter.is_none_or(|counter| {
        !counter.is_empty() && counter.bytes().all(|byte| byte.is_ascii_digit())
    });
    stamp_ok && counter_ok
}

fn prune_timestamped_backups(path: &Path) -> io::Result<()> {
    let backups = timestamped_backups(path)?;
    let excess = backups.len().saturating_sub(MAX_TIMESTAMPED_BACKUPS);
    for old in &backups[..excess] {
        fs::remove_file(old)?;
    }
    Ok(())
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".backup");
    path.with_file_name(name)
}

/// The file a write to `path` must replace: symlinks are followed (also dangling ones) so the
/// link itself is never replaced by a regular file.
pub fn resolve_real_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(real) => Ok(real),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if let Ok(target) = fs::read_link(path) {
                let target = match path.parent() {
                    Some(parent) if target.is_relative() => parent.join(target),
                    _ => target,
                };
                return Ok(target);
            }
            let parent = path
                .parent()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no name"))?;
            Ok(fs::canonicalize(parent)?.join(name))
        }
        Err(err) => Err(err),
    }
}

#[cfg(unix)]
fn file_mode(metadata: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    metadata.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn file_mode(_metadata: &fs::Metadata) -> u32 {
    NEW_FILE_MODE
}

/// `path` relative to the home directory (`~/…`) for display and logs.
pub fn display_path(path: &Path) -> String {
    if let Some(home) = dirs::home_dir()
        && let Ok(relative) = path.strip_prefix(&home)
    {
        return format!("~/{}", relative.display());
    }
    path.display().to_string()
}

/// Creates the rules source from [`RULES_TEMPLATE`] when it does not exist.
pub fn ensure_rules_source(path: &Path) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_atomic(path, RULES_TEMPLATE.as_bytes(), NEW_FILE_MODE)
}

/// Stores the last results as JSON so they survive restarts.
pub fn save_results(path: &Path, results: &[TargetResult]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(results).map_err(io::Error::other)?;
    write_atomic(path, &json, NEW_FILE_MODE)
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
