use std::path::PathBuf;

use chrono::{DateTime, Local};
use futures::FutureExt as _;
use futures::future::BoxFuture;
use settings::Setting as _;
use sync::{SubagentResult, SubagentSyncInput, SubagentSyncReport, plugin_result};
use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use super::accounts::{AccountStore, AccountStoreEvent};
use super::paths::WorkspacePaths;
use super::rules::sync::TargetOutcome;
use super::rules::targets::GlobalLocations;
use super::settings::AgentWorkspaceSettings;

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod manifest;
pub mod opencode;
pub mod source;
pub mod sync;

pub use source::SubagentSource;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentSyncEvent {
    Started,
    Synced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentSyncStatus {
    NeverSynced,
    Syncing,
    Synced { at: DateTime<Local> },
    Failed(String),
}

/// Writes the subagents source folder into every CLI's format.
pub struct SubagentSync {
    status: SubagentSyncStatus,
    sources: Vec<SubagentSource>,
    results: Vec<SubagentResult>,
    started: bool,
    resync_requested: bool,
    #[cfg(not(target_family = "wasm"))]
    watcher: Option<warpui::ModelHandle<watcher::BulkFilesystemWatcher>>,
}

impl Default for SubagentSync {
    fn default() -> Self {
        Self::new()
    }
}

impl SubagentSync {
    pub fn new() -> Self {
        Self {
            status: SubagentSyncStatus::NeverSynced,
            sources: Vec::new(),
            results: Vec::new(),
            started: false,
            resync_requested: false,
            #[cfg(not(target_family = "wasm"))]
            watcher: None,
        }
    }

    /// Subscribes to source and account changes and runs the startup sync when automatic sync is
    /// on. Calling it again does nothing.
    pub fn start(&mut self, ctx: &mut ModelContext<Self>) {
        if self.started || !super::is_enabled() {
            return;
        }
        self.started = true;
        if ctx.has_singleton_model::<AccountStore>() {
            ctx.subscribe_to_model(
                &AccountStore::handle(ctx),
                |me, _, event, ctx| match event {
                    AccountStoreEvent::AccountsChanged => me.sync_if_automatic(ctx),
                },
            );
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(paths) = WorkspacePaths::from_app() {
            self.watcher = super::rules::watch::watch_dir(
                &paths.subagents_source_dir(),
                |path| path.extension().is_some_and(|ext| ext == "md"),
                ctx,
                |me, ctx| me.sync_if_automatic(ctx),
            );
        }
        self.sync_if_automatic(ctx);
    }

    pub fn status(&self) -> &SubagentSyncStatus {
        &self.status
    }

    pub fn sources(&self) -> &[SubagentSource] {
        &self.sources
    }

    pub fn results(&self) -> &[SubagentResult] {
        &self.results
    }

    pub fn is_syncing(&self) -> bool {
        self.status == SubagentSyncStatus::Syncing
    }

    pub fn source_dir() -> Option<PathBuf> {
        WorkspacePaths::from_app().map(|paths| paths.subagents_source_dir())
    }

    fn sync_if_automatic(&mut self, ctx: &mut ModelContext<Self>) {
        if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value() {
            self.sync_now(ctx);
        }
    }

    /// Syncs on a background thread, then installs the Antigravity plugin when it changed. A
    /// request while a sync runs queues one more sync.
    pub fn sync_now(&mut self, ctx: &mut ModelContext<Self>) {
        if !super::is_enabled() {
            return;
        }
        if self.is_syncing() {
            self.resync_requested = true;
            return;
        }
        let Some(input) = sync_input(ctx) else {
            self.status =
                SubagentSyncStatus::Failed("the Warp home directory is unknown".to_owned());
            ctx.emit(SubagentSyncEvent::Synced);
            return;
        };
        self.status = SubagentSyncStatus::Syncing;
        ctx.emit(SubagentSyncEvent::Started);
        ctx.notify();
        let manifest_path = input.manifest_path.clone();
        let path_future = interactive_path(ctx);
        ctx.spawn(
            async move {
                let mut report = sync::sync_subagents(&input);
                install_antigravity(&mut report, &manifest_path, path_future).await;
                report
            },
            |me, report, ctx| me.finish_sync(report, ctx),
        );
    }

    fn finish_sync(&mut self, report: SubagentSyncReport, ctx: &mut ModelContext<Self>) {
        for result in report
            .results
            .iter()
            .filter(|result| result.outcome.is_failure())
        {
            log::warn!(
                "Failed to sync subagent {} to {}",
                result.subagent,
                super::rules::sync::display_path(&result.path)
            );
        }
        self.status = match report.error {
            Some(message) => SubagentSyncStatus::Failed(message),
            None => SubagentSyncStatus::Synced { at: Local::now() },
        };
        self.sources = report.sources;
        self.results = report.results;
        ctx.emit(SubagentSyncEvent::Synced);
        ctx.notify();
        if std::mem::take(&mut self.resync_requested) {
            self.sync_now(ctx);
        }
    }
}

fn sync_input(ctx: &AppContext) -> Option<SubagentSyncInput> {
    let paths = WorkspacePaths::from_app()?;
    let settings = AgentWorkspaceSettings::as_ref(ctx);
    Some(SubagentSyncInput {
        source_dir: paths.subagents_source_dir(),
        manifest_path: paths.sync_state_dir().join(manifest::MANIFEST_FILE),
        plugin_dir: paths.antigravity_plugin_dir(),
        accounts: super::rules::account_locations(ctx),
        global: GlobalLocations::from_env(),
        targets: settings.subagent_targets.value().clone(),
    })
}

async fn install_antigravity(
    report: &mut SubagentSyncReport,
    manifest_path: &std::path::Path,
    path_future: BoxFuture<'static, Option<String>>,
) {
    let Some(plugin) = report.antigravity.clone() else {
        return;
    };
    if !plugin.needs_install {
        report
            .results
            .push(plugin_result(&plugin.dir, TargetOutcome::Unchanged));
        return;
    }
    let path_env = path_future.await;
    let Some(agy) = antigravity::resolve_agy(path_env.as_deref()) else {
        report.results.push(plugin_result(
            &plugin.dir,
            TargetOutcome::Failed("agy not found".to_owned()),
        ));
        return;
    };
    let outcome = match antigravity::install_plugin(agy, plugin.dir.clone(), path_env).await {
        Ok(()) => match sync::record_installed_plugin(manifest_path, &plugin.hash) {
            Ok(()) => TargetOutcome::Written,
            Err(err) => TargetOutcome::Failed(format!("installed, but {err}")),
        },
        Err(message) => TargetOutcome::Failed(message),
    };
    report.results.push(plugin_result(&plugin.dir, outcome));
}

#[cfg(feature = "local_tty")]
fn interactive_path(ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
    use crate::terminal::local_shell::LocalShellState;

    if !ctx.has_singleton_model::<LocalShellState>() {
        return futures::future::ready(None).boxed();
    }
    LocalShellState::handle(ctx)
        .update(ctx, |shell_state, ctx| {
            shell_state.get_interactive_path_env_var(ctx)
        })
        .boxed()
}

#[cfg(not(feature = "local_tty"))]
fn interactive_path(_ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
    futures::future::ready(None).boxed()
}

impl Entity for SubagentSync {
    type Event = SubagentSyncEvent;
}

impl SingletonEntity for SubagentSync {}
