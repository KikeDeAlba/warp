use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::managed_block::apply_managed_block;
use super::render::{RenderAgent, render_for_agent};
use super::targets::RulesDestination;
use crate::agent_workspace::fs_util::write_atomic;

/// Mode for a rules file Warp creates.
const NEW_FILE_MODE: u32 = 0o644;

pub const RULES_TEMPLATE: &str = "# Rules

General rules for every coding agent. Warp writes this file into each agent CLI's user-level
rules file between `<!-- warp:rules:begin -->` and `<!-- warp:rules:end -->`.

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

/// Writes the block into `path`, keeping the previous content as `<file>.backup`. Returns whether
/// the file changed and the block warnings.
pub fn write_managed_block(path: &Path, rendered: &str) -> io::Result<(bool, Vec<String>)> {
    let existing = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let outcome = apply_managed_block(existing.as_deref(), rendered);
    let warnings = outcome
        .warnings
        .iter()
        .map(ToString::to_string)
        .collect();
    if !outcome.changed {
        return Ok((false, warnings));
    }
    let mode = match fs::metadata(path) {
        Ok(metadata) => file_mode(&metadata),
        Err(_) => NEW_FILE_MODE,
    };
    if existing.is_some() {
        fs::copy(path, backup_path(path))?;
    }
    write_atomic(path, outcome.content.as_bytes(), mode)?;
    Ok((true, warnings))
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
