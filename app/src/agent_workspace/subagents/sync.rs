use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::antigravity::{PluginBuild, build_plugin, write_plugin};
use super::claude::subagent_for_claude;
use super::codex::subagent_for_codex;
use super::manifest::{Manifest, OwnedWrite, StaleRemoval};
use super::opencode::subagent_for_opencode;
use super::source::{SubagentSource, load_sources};
use crate::agent_workspace::fs_util::ensure_within_account;
use crate::agent_workspace::rules::sync::{TargetOutcome, display_path};
use crate::agent_workspace::rules::targets::{AccountLocation, DestinationScope, GlobalLocations};
use crate::agent_workspace::settings::SubagentTarget;

/// Everything a sync needs, gathered on the main thread.
#[derive(Clone, Debug)]
pub struct SubagentSyncInput {
    pub source_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub plugin_dir: PathBuf,
    pub accounts: Vec<AccountLocation>,
    pub global: Option<GlobalLocations>,
    pub targets: Vec<SubagentTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentResult {
    pub target: SubagentTarget,
    pub scope: String,
    pub subagent: String,
    pub path: PathBuf,
    pub outcome: TargetOutcome,
}

/// The generated Antigravity plugin, to be installed with `agy` when it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AntigravityPlugin {
    pub dir: PathBuf,
    pub hash: String,
    pub needs_install: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubagentSyncReport {
    pub sources: Vec<SubagentSource>,
    pub results: Vec<SubagentResult>,
    pub removed: Vec<(PathBuf, StaleRemoval)>,
    pub antigravity: Option<AntigravityPlugin>,
    pub error: Option<String>,
}

struct Destination {
    target: SubagentTarget,
    scope: DestinationScope,
    account_dir: Option<PathBuf>,
    dir: PathBuf,
    extension: &'static str,
    renderer: Renderer,
}

type Renderer = fn(&str, &str) -> String;

impl Destination {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.{}", self.extension))
    }

    fn render(&self, source: &SubagentSource) -> String {
        (self.renderer)(&source.markdown, &source.name)
    }
}

fn file_destinations(input: &SubagentSyncInput, targets: &[SubagentTarget]) -> Vec<Destination> {
    let mut destinations = Vec::new();
    let enabled = |target| targets.contains(&target);
    for account in &input.accounts {
        let scope = DestinationScope::Account(account.name.clone());
        if enabled(SubagentTarget::Claude) {
            destinations.push(Destination {
                target: SubagentTarget::Claude,
                scope: scope.clone(),
                account_dir: Some(account.dir.clone()),
                dir: account.claude_dir().join("agents"),
                extension: "md",
                renderer: subagent_for_claude,
            });
        }
        if enabled(SubagentTarget::Codex) {
            destinations.push(Destination {
                target: SubagentTarget::Codex,
                scope,
                account_dir: Some(account.dir.clone()),
                dir: account.codex_dir().join("agents"),
                extension: "toml",
                renderer: subagent_for_codex,
            });
        }
    }
    if let Some(global) = &input.global {
        let globals: [(SubagentTarget, &PathBuf, &'static str, Renderer); 3] = [
            (
                SubagentTarget::Claude,
                &global.claude_dir,
                "md",
                subagent_for_claude,
            ),
            (
                SubagentTarget::Codex,
                &global.codex_dir,
                "toml",
                subagent_for_codex,
            ),
            (
                SubagentTarget::OpenCode,
                &global.opencode_dir,
                "md",
                subagent_for_opencode,
            ),
        ];
        for (target, cli_dir, extension, renderer) in globals {
            if enabled(target) {
                destinations.push(Destination {
                    target,
                    scope: DestinationScope::Global,
                    account_dir: None,
                    dir: cli_dir.join("agents"),
                    extension,
                    renderer,
                });
            }
        }
    }
    destinations
}

/// Writes every valid subagent to every destination, removes files of subagents that no longer
/// exist and regenerates the Antigravity plugin. Without any source file nothing is touched.
pub fn sync_subagents(input: &SubagentSyncInput) -> SubagentSyncReport {
    let sources = match load_sources(&input.source_dir) {
        Ok(sources) => sources,
        Err(err) => {
            return SubagentSyncReport {
                error: Some(format!("cannot read the subagents folder: {err}")),
                ..SubagentSyncReport::default()
            };
        }
    };
    if sources.is_empty() {
        return SubagentSyncReport::default();
    }
    let mut manifest = Manifest::load(&input.manifest_path);
    let mut results = Vec::new();
    let mut keep: HashSet<PathBuf> = HashSet::new();

    for destination in file_destinations(input, &input.targets) {
        let cli_dir = destination.dir.parent().unwrap_or(&destination.dir);
        let available = destination.scope.creates_parent() || cli_dir.exists();
        for source in &sources {
            let path = destination.path(&source.name);
            keep.insert(path.clone());
            if !source.is_valid() {
                continue;
            }
            let guard = destination
                .account_dir
                .as_ref()
                .map(|account_dir| ensure_within_account(account_dir, &path))
                .transpose();
            let outcome = if let Err(err) = guard {
                TargetOutcome::Failed(err.to_string())
            } else if !available {
                TargetOutcome::Skipped(format!("{} does not exist", display_path(cli_dir)))
            } else {
                match manifest.write_owned(&path, &destination.render(source)) {
                    Ok(OwnedWrite::Written) => TargetOutcome::Written,
                    Ok(OwnedWrite::Unchanged) => TargetOutcome::Unchanged,
                    Ok(OwnedWrite::Unmanaged) => {
                        TargetOutcome::Failed("exists and not managed by Warp".to_owned())
                    }
                    Err(err) => TargetOutcome::Failed(err.to_string()),
                }
            };
            results.push(SubagentResult {
                target: destination.target,
                scope: destination.scope.label(),
                subagent: source.name.clone(),
                path,
                outcome,
            });
        }
    }

    let all_targets: Vec<SubagentTarget> = enum_iterator::all::<SubagentTarget>().collect();
    let known_dirs: Vec<PathBuf> = file_destinations(input, &all_targets)
        .into_iter()
        .map(|destination| destination.dir)
        .collect();
    let removed = manifest.remove_stale(&keep, &known_dirs);

    let antigravity = input
        .targets
        .contains(&SubagentTarget::Antigravity)
        .then(|| sync_antigravity(input, &sources, &manifest, &mut results))
        .flatten();

    let error = manifest
        .save(&input.manifest_path)
        .err()
        .map(|err| format!("cannot save the subagents manifest: {err}"));

    SubagentSyncReport {
        sources,
        results,
        removed,
        antigravity,
        error,
    }
}

fn sync_antigravity(
    input: &SubagentSyncInput,
    sources: &[SubagentSource],
    manifest: &Manifest,
    results: &mut Vec<SubagentResult>,
) -> Option<AntigravityPlugin> {
    let build: PluginBuild = build_plugin(sources);
    for (name, reason) in &build.skipped {
        results.push(SubagentResult {
            target: SubagentTarget::Antigravity,
            scope: "plugin".to_owned(),
            subagent: name.clone(),
            path: input.plugin_dir.join("agents").join(format!("{name}.md")),
            outcome: TargetOutcome::Skipped(reason.clone()),
        });
    }
    let hash = build.hash();
    let needs_install = manifest.antigravity_hash.as_deref() != Some(hash.as_str());
    if (needs_install || !input.plugin_dir.exists())
        && let Err(err) = write_plugin(&input.plugin_dir, &build)
    {
        results.push(plugin_result(
            &input.plugin_dir,
            TargetOutcome::Failed(format!("cannot write the plugin: {err}")),
        ));
        return None;
    }
    Some(AntigravityPlugin {
        dir: input.plugin_dir.clone(),
        hash,
        needs_install,
    })
}

/// Scope of the result row that reports the `agy plugin install` step.
pub const PLUGIN_INSTALL_SCOPE: &str = "install";

/// The result row of the Antigravity plugin installation.
pub fn plugin_result(dir: &Path, outcome: TargetOutcome) -> SubagentResult {
    SubagentResult {
        target: SubagentTarget::Antigravity,
        scope: PLUGIN_INSTALL_SCOPE.to_owned(),
        subagent: super::antigravity::PLUGIN_NAME.to_owned(),
        path: dir.to_path_buf(),
        outcome,
    }
}

/// Records the installed plugin hash so the next sync skips `agy` while nothing changed.
pub fn record_installed_plugin(manifest_path: &Path, hash: &str) -> std::io::Result<()> {
    let mut manifest = Manifest::load(manifest_path);
    manifest.antigravity_hash = Some(hash.to_owned());
    manifest.save(manifest_path)
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
