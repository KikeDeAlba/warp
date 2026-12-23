use std::path::PathBuf;

use chrono::{DateTime, Local};
use settings::Setting as _;
use targets::{AccountLocation, GlobalLocations, RulesDestination, rules_destinations};
use warp_core::safe_warn;
use warpui::{Entity, ModelContext, SingletonEntity};

use super::accounts::{AccountStore, AccountStoreEvent};
use super::paths::WorkspacePaths;
use super::settings::{AgentWorkspaceSettings, RulesTarget, clamp_max_parallel_subagents};

pub mod managed_block;
pub mod render;
pub mod sync;
pub mod targets;
pub(crate) mod watch;

pub use sync::{TargetOutcome, TargetResult};

const LAST_RESULTS_FILE: &str = "rules_last.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulesSyncEvent {
    Started,
    Synced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulesSyncStatus {
    NeverSynced,
    Syncing,
    SourceMissing,
    Synced { at: DateTime<Local> },
    Failed(String),
}

/// Renders `RULES.md` into every rules destination.
pub struct RulesSync {
    status: RulesSyncStatus,
    results: Vec<TargetResult>,
    source_exists: bool,
    started: bool,
    resync_requested: bool,
    #[cfg(not(target_family = "wasm"))]
    watcher: Option<warpui::ModelHandle<watcher::BulkFilesystemWatcher>>,
}

impl Default for RulesSync {
    fn default() -> Self {
        Self::new()
    }
}

impl RulesSync {
    pub fn new() -> Self {
        Self {
            status: RulesSyncStatus::NeverSynced,
            results: Vec::new(),
            source_exists: false,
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
        self.refresh_source_exists(ctx);
        if ctx.has_singleton_model::<AccountStore>() {
            ctx.subscribe_to_model(
                &AccountStore::handle(ctx),
                |me, _, event, ctx| match event {
                    AccountStoreEvent::AccountsChanged => me.sync_if_automatic(ctx),
                    AccountStoreEvent::ImportFinished { .. } => {}
                },
            );
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(paths) = WorkspacePaths::from_app() {
            self.watcher = watch::watch_file_parent(&paths.rules_source(), ctx, |me, ctx| {
                me.refresh_source_exists(ctx);
                me.sync_if_automatic(ctx)
            });
        }
        self.sync_if_automatic(ctx);
    }

    pub fn status(&self) -> &RulesSyncStatus {
        &self.status
    }

    pub fn results(&self) -> &[TargetResult] {
        &self.results
    }

    pub fn is_syncing(&self) -> bool {
        self.status == RulesSyncStatus::Syncing
    }

    /// Whether `RULES.md` existed the last time it was checked: at start, after each sync, on
    /// every change in its folder and after [`RulesSync::ensure_source`]. Cached so rendering
    /// never touches the file system.
    pub fn source_exists(&self) -> bool {
        self.source_exists
    }

    pub fn refresh_source_exists(&mut self, ctx: &mut ModelContext<Self>) {
        let exists = Self::source_path().is_some_and(|path| path.is_file());
        self.set_source_exists(exists, ctx);
    }

    fn set_source_exists(&mut self, exists: bool, ctx: &mut ModelContext<Self>) {
        if self.source_exists != exists {
            self.source_exists = exists;
            ctx.notify();
        }
    }

    pub fn source_path() -> Option<PathBuf> {
        WorkspacePaths::from_app().map(|paths| paths.rules_source())
    }

    /// The source path, created from the template when missing. Only called when the user asks
    /// for it; syncing never creates the source.
    pub fn ensure_source() -> std::io::Result<PathBuf> {
        let path = Self::source_path().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the Warp home directory is unknown",
            )
        })?;
        sync::ensure_rules_source(&path)?;
        Ok(path)
    }

    /// Every destination the next sync would write.
    pub fn destinations(ctx: &warpui::AppContext) -> Vec<RulesDestination> {
        let settings = AgentWorkspaceSettings::as_ref(ctx);
        let targets: Vec<RulesTarget> = settings.rules_targets.value().clone();
        let global = settings
            .rules_include_global
            .value()
            .then(GlobalLocations::from_env)
            .flatten();
        rules_destinations(&account_locations(ctx), global.as_ref(), &targets)
    }

    pub fn max_parallel_subagents(ctx: &warpui::AppContext) -> u32 {
        clamp_max_parallel_subagents(
            *AgentWorkspaceSettings::as_ref(ctx)
                .max_parallel_subagents
                .value(),
        )
    }

    fn sync_if_automatic(&mut self, ctx: &mut ModelContext<Self>) {
        if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value() {
            self.sync_now(ctx);
        }
    }

    /// Syncs every destination on a background thread. A request while a sync runs queues one
    /// more sync.
    pub fn sync_now(&mut self, ctx: &mut ModelContext<Self>) {
        if !super::is_enabled() {
            return;
        }
        if self.is_syncing() {
            self.resync_requested = true;
            return;
        }
        let Some(paths) = WorkspacePaths::from_app() else {
            self.status = RulesSyncStatus::Failed("the Warp home directory is unknown".to_owned());
            ctx.emit(RulesSyncEvent::Synced);
            return;
        };
        let destinations = Self::destinations(ctx);
        let max_parallel = Self::max_parallel_subagents(ctx);
        self.status = RulesSyncStatus::Syncing;
        ctx.emit(RulesSyncEvent::Started);
        ctx.notify();
        ctx.spawn(
            async move { run_sync(&paths, &destinations, max_parallel) },
            |me, outcome, ctx| {
                match outcome {
                    SyncRun::SourceMissing => {
                        me.status = RulesSyncStatus::SourceMissing;
                        me.results.clear();
                        me.set_source_exists(false, ctx);
                    }
                    SyncRun::Failed(message) => me.status = RulesSyncStatus::Failed(message),
                    SyncRun::Done(results) => {
                        me.status = RulesSyncStatus::Synced { at: Local::now() };
                        me.results = results;
                        me.set_source_exists(true, ctx);
                    }
                }
                ctx.emit(RulesSyncEvent::Synced);
                ctx.notify();
                if std::mem::take(&mut me.resync_requested) {
                    me.sync_now(ctx);
                }
            },
        );
    }
}

enum SyncRun {
    SourceMissing,
    Failed(String),
    Done(Vec<TargetResult>),
}

fn run_sync(
    paths: &WorkspacePaths,
    destinations: &[RulesDestination],
    max_parallel_subagents: u32,
) -> SyncRun {
    let source = match std::fs::read_to_string(paths.rules_source()) {
        Ok(source) => source,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return SyncRun::SourceMissing,
        Err(err) => return SyncRun::Failed(err.to_string()),
    };
    let source = render::substitute_placeholders(&source, max_parallel_subagents);
    let results = sync::sync_rules(&source, destinations);
    for result in results.iter().filter(|result| result.outcome.is_failure()) {
        safe_warn!(
            safe: ("Failed to sync agent rules to a {} destination", result.agent.names()[0]),
            full: (
                "Failed to sync agent rules to {}: {}",
                sync::display_path(&result.path),
                result.outcome.summary()
            )
        );
    }
    if let Err(err) = sync::save_results(&last_results_path(paths), &results) {
        log::warn!("Failed to store agent rules sync results: {err}");
    }
    SyncRun::Done(results)
}

fn last_results_path(paths: &WorkspacePaths) -> PathBuf {
    paths.sync_state_dir().join(LAST_RESULTS_FILE)
}

/// Account directories known to the account store.
pub(crate) fn account_locations(ctx: &warpui::AppContext) -> Vec<AccountLocation> {
    if !ctx.has_singleton_model::<AccountStore>() {
        return Vec::new();
    }
    AccountStore::as_ref(ctx)
        .accounts()
        .iter()
        .map(|account| AccountLocation {
            name: account.name.clone(),
            dir: account.dir.clone(),
        })
        .collect()
}

impl Entity for RulesSync {
    type Event = RulesSyncEvent;
}

impl SingletonEntity for RulesSync {}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
