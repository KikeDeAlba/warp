use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use futures::future::BoxFuture;
use instant::Instant;
use settings::Setting as _;
use warp_errors::report_if_error;
use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use super::gaze::types::GazeStatus;
pub use super::gaze::types::is_error_code;
use super::gaze::types::{Brain, PendingNote, error_codes};
use super::gaze::{GazeAvailability, GazeClient, GazeError, brain as gaze_brain, pending, status};
use super::ids::{BrainName, SessionId};
use super::paths::WorkspacePaths;
use super::session::{AgentWorkspaceEvent, AgentWorkspaceModel};
use super::settings::{AgentWorkspaceSettings, parse_brain_list};

pub mod lifecycle;
pub mod picker;
pub mod picker_model;
pub mod session_file;
pub mod sharing;
pub mod tab_menu;

pub use lifecycle::BrainChange;
use session_file::SessionFileWriter;
use sharing::{Sharing, SharingSnapshot};
pub use tab_menu::{
    BRAINS_SUBMENU_LABEL, BrainsTabAction, handle_tab_action, indicator_label, on_tab_menu_opened,
    session_brains, tab_indicator, tab_menu_items,
};

/// How long a cached `brain ls` result is considered fresh.
pub const BRAIN_LIST_MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsModelEvent {
    /// The cached brains, pending notes or loading state changed.
    Changed,
    OperationSucceeded(String),
    OperationFailed(String),
    /// `brain rm` refused a brain that still has notes; deleting needs `--force`.
    RemovalNeedsForce(BrainName),
}

/// Cached brain list and pending notes from gaze, and the writer of the per-pane brains files.
#[derive(Default)]
pub struct BrainsModel {
    started: bool,
    writer: Option<SessionFileWriter>,
    /// Sessions whose existing brains file Warp could not read; it is neither rewritten nor
    /// deleted until the user picks brains for the pane.
    protected_files: HashSet<SessionId>,
    brains: Vec<Brain>,
    pending: Vec<PendingNote>,
    brains_refreshed_at: Option<Instant>,
    brains_loading: bool,
    pending_loading: bool,
    load_error: Option<String>,
    shared_projects: Option<Vec<String>>,
    sharing_loading: bool,
}

impl BrainsModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts writing brains files for every bound pane and loads the brain list. Idempotent;
    /// does nothing while the feature is off.
    pub fn start(&mut self, ctx: &mut ModelContext<Self>) {
        let dir = WorkspacePaths::from_app().map(|paths| paths.brain_sessions_dir());
        self.start_in(dir, ctx);
    }

    /// [`Self::start`] writing brains files into `dir`.
    pub fn start_in(&mut self, dir: Option<PathBuf>, ctx: &mut ModelContext<Self>) {
        if self.started || !super::is_enabled() || !ctx.has_singleton_model::<AgentWorkspaceModel>()
        {
            return;
        }
        self.started = true;
        self.writer = dir.and_then(|dir| {
            SessionFileWriter::spawn(dir)
                .inspect_err(|err| log::warn!("Failed to start the brains session writer: {err}"))
                .ok()
        });
        let workspace = AgentWorkspaceModel::handle(ctx);
        ctx.subscribe_to_model(&workspace, |model, workspace, event, ctx| {
            model.handle_workspace_event(&workspace, event, ctx);
        });
        if let Some(writer) = &self.writer {
            for (session, binding) in workspace.as_ref(ctx).iter() {
                if !self.protected_files.contains(session) {
                    writer.write(*session, binding.brains.clone());
                }
            }
        }
        self.refresh_brains(ctx);
    }

    fn handle_workspace_event(
        &mut self,
        workspace: &warpui::ModelHandle<AgentWorkspaceModel>,
        event: &AgentWorkspaceEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        match event {
            AgentWorkspaceEvent::Bound(session) | AgentWorkspaceEvent::BrainsChanged(session) => {
                if matches!(event, AgentWorkspaceEvent::BrainsChanged(_)) {
                    self.protected_files.remove(session);
                }
                if let (Some(writer), Some(binding), false) = (
                    &self.writer,
                    workspace.as_ref(ctx).binding(*session),
                    self.protected_files.contains(session),
                ) {
                    writer.write(*session, binding.brains.clone());
                }
                if matches!(event, AgentWorkspaceEvent::Bound(_)) {
                    self.refresh_brains_if_stale(ctx);
                }
            }
            AgentWorkspaceEvent::Unbound(session) => {
                if !self.protected_files.remove(session)
                    && let Some(writer) = &self.writer
                {
                    writer.delete(*session);
                }
            }
        }
        ctx.emit(BrainsModelEvent::Changed);
    }

    /// Keeps the brains file of `session` as it is (see `protected_files`).
    pub fn protect_session_file(&mut self, session: SessionId) {
        self.protected_files.insert(session);
    }

    /// Whether the pane's brains file was unreadable and is left untouched.
    pub fn is_session_file_protected(&self, session: SessionId) -> bool {
        self.protected_files.contains(&session)
    }

    pub fn collect_garbage(&self, keep: HashSet<SessionId>) {
        if let Some(writer) = &self.writer {
            writer.collect_garbage(keep);
        }
    }

    /// Blocks until every pending brains file change has been applied.
    pub fn flush_session_files(&self) {
        if let Some(writer) = &self.writer {
            writer.flush();
        }
    }

    pub fn brains(&self) -> &[Brain] {
        &self.brains
    }

    pub fn pending(&self) -> &[PendingNote] {
        &self.pending
    }

    pub fn sharing_snapshot(&self) -> SharingSnapshot {
        SharingSnapshot::new(&self.brains, self.shared_projects.clone())
    }

    pub fn sharing(&self, brain: &str) -> Sharing {
        self.sharing_snapshot().sharing(brain)
    }

    pub fn set_status(&mut self, status: &GazeStatus, ctx: &mut ModelContext<Self>) {
        self.shared_projects = Some(sharing::shared_projects(status));
        ctx.emit(BrainsModelEvent::Changed);
    }

    pub fn refresh_sharing(&mut self, ctx: &mut ModelContext<Self>) {
        if self.sharing_loading || !ctx.has_singleton_model::<GazeClient>() {
            return;
        }
        self.sharing_loading = true;
        let client = GazeClient::as_ref(ctx).clone();
        let future = status::gaze_status(&client, ctx);
        ctx.spawn(future, |model, result, ctx| {
            model.sharing_loading = false;
            match result {
                Ok(status) => model.set_status(&status, ctx),
                Err(_) => {
                    model.shared_projects = None;
                    ctx.emit(BrainsModelEvent::Changed);
                }
            }
        });
    }

    pub fn is_loading(&self) -> bool {
        self.brains_loading || self.pending_loading
    }

    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    pub fn availability(ctx: &AppContext) -> GazeAvailability {
        if ctx.has_singleton_model::<GazeClient>() {
            GazeClient::as_ref(ctx).availability()
        } else {
            GazeAvailability::Unknown
        }
    }

    pub fn refresh_brains_if_stale(&mut self, ctx: &mut ModelContext<Self>) {
        let fresh = self
            .brains_refreshed_at
            .is_some_and(|at| at.elapsed() < BRAIN_LIST_MAX_AGE);
        if !fresh {
            self.refresh_brains(ctx);
        }
    }

    pub fn refresh_brains(&mut self, ctx: &mut ModelContext<Self>) {
        if self.brains_loading || !ctx.has_singleton_model::<GazeClient>() {
            return;
        }
        self.brains_loading = true;
        let client = GazeClient::as_ref(ctx).clone();
        let future = gaze_brain::brain_ls(&client, ctx);
        ctx.spawn(future, |model, result, ctx| {
            model.brains_loading = false;
            model.brains_refreshed_at = Some(Instant::now());
            match result {
                Ok(brains) => {
                    model.brains = brains;
                    model.load_error = None;
                }
                Err(err) => {
                    if matches!(err, GazeError::Missing | GazeError::Incompatible(_)) {
                        model.brains.clear();
                    }
                    model.load_error = Some(error_message(&err));
                }
            }
            ctx.emit(BrainsModelEvent::Changed);
        });
        ctx.emit(BrainsModelEvent::Changed);
    }

    pub fn refresh_pending(&mut self, ctx: &mut ModelContext<Self>) {
        if self.pending_loading || !ctx.has_singleton_model::<GazeClient>() {
            return;
        }
        self.pending_loading = true;
        let client = GazeClient::as_ref(ctx).clone();
        let future = pending::pending_ls(&client, None, None, ctx);
        ctx.spawn(future, |model, result, ctx| {
            model.pending_loading = false;
            match result {
                Ok(notes) => model.pending = notes,
                Err(err) => {
                    if matches!(err, GazeError::Missing | GazeError::Incompatible(_)) {
                        model.pending.clear();
                    }
                }
            }
            ctx.emit(BrainsModelEvent::Changed);
        });
    }

    pub fn refresh_all(&mut self, ctx: &mut ModelContext<Self>) {
        self.refresh_brains(ctx);
        self.refresh_pending(ctx);
        self.refresh_sharing(ctx);
    }

    pub fn create_brain(
        &mut self,
        name: BrainName,
        title: Option<String>,
        ctx: &mut ModelContext<Self>,
    ) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = gaze_brain::brain_create(&client, &name, title.as_deref(), ctx);
        self.run_operation(
            future,
            move |_, brain, _| format!("Created brain {}", brain.name),
            ctx,
        );
    }

    pub fn rename_brain(
        &mut self,
        from: BrainName,
        to: BrainName,
        share: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = gaze_brain::brain_rename(&client, &from, &to, share, ctx);
        self.run_operation(
            future,
            move |_, _, ctx| {
                let message = format!("Renamed {from} to {to}");
                apply_brain_change(&BrainChange::Renamed { from, to }, ctx);
                message
            },
            ctx,
        );
    }

    pub fn remove_brain(&mut self, name: BrainName, force: bool, ctx: &mut ModelContext<Self>) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = gaze_brain::brain_rm(&client, &name, force, ctx);
        ctx.spawn(future, move |model, result, ctx| {
            match result {
                Ok(_) => {
                    let message = format!("Deleted brain {name}");
                    apply_brain_change(&BrainChange::Removed(name), ctx);
                    ctx.emit(BrainsModelEvent::OperationSucceeded(message));
                }
                Err(GazeError::Api { code, .. })
                    if is_error_code(&code, error_codes::NOT_EMPTY) =>
                {
                    ctx.emit(BrainsModelEvent::RemovalNeedsForce(name));
                }
                Err(err) => ctx.emit(BrainsModelEvent::OperationFailed(error_message(&err))),
            }
            model.refresh_all(ctx);
        });
    }

    pub fn merge_brain(
        &mut self,
        from: BrainName,
        into: BrainName,
        share: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = gaze_brain::brain_merge(&client, &from, &into, share, ctx);
        self.run_operation(
            future,
            move |_, merge, ctx| {
                let message = format!(
                    "Merged {from} into {into} ({} notes moved)",
                    merge.moved_notes
                );
                apply_brain_change(&BrainChange::Merged { from, into }, ctx);
                message
            },
            ctx,
        );
    }

    pub fn assign_pending(&mut self, id: String, brain: BrainName, ctx: &mut ModelContext<Self>) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = pending::pending_assign(&client, &id, &brain, ctx);
        self.run_operation(
            future,
            move |model, assignment, _| {
                model.pending.retain(|note| note.id != assignment.id);
                format!("Assigned the note to {}", assignment.brain)
            },
            ctx,
        );
    }

    pub fn discard_pending(&mut self, id: String, ctx: &mut ModelContext<Self>) {
        let Some(client) = client(ctx) else {
            return;
        };
        let future = pending::pending_discard(&client, &id, ctx);
        self.run_operation(
            future,
            move |model, discard, _| {
                model.pending.retain(|note| note.id != discard.id);
                "Discarded the note".to_owned()
            },
            ctx,
        );
    }

    pub fn set_default_brains(&mut self, brains: &[BrainName], ctx: &mut ModelContext<Self>) {
        update_default_brains(ctx, |_| brains.to_vec());
        ctx.emit(BrainsModelEvent::Changed);
    }

    fn run_operation<T, F>(
        &mut self,
        future: BoxFuture<'static, Result<T, GazeError>>,
        on_success: F,
        ctx: &mut ModelContext<Self>,
    ) where
        T: Send + 'static,
        F: FnOnce(&mut Self, T, &mut ModelContext<Self>) -> String + 'static,
    {
        ctx.spawn(future, move |model, result, ctx| {
            match result {
                Ok(data) => {
                    let message = on_success(model, data, ctx);
                    ctx.emit(BrainsModelEvent::OperationSucceeded(message));
                }
                Err(err) => ctx.emit(BrainsModelEvent::OperationFailed(error_message(&err))),
            }
            model.refresh_all(ctx);
        });
    }
}

impl Entity for BrainsModel {
    type Event = BrainsModelEvent;
}

impl SingletonEntity for BrainsModel {}

fn client(ctx: &AppContext) -> Option<GazeClient> {
    ctx.has_singleton_model::<GazeClient>()
        .then(|| GazeClient::as_ref(ctx).clone())
}

/// User-facing text for a failed gaze command. Never includes gaze's stderr.
pub fn error_message(error: &GazeError) -> String {
    match error {
        GazeError::Missing => "gaze not found".to_owned(),
        GazeError::Api { message, .. } => message.clone(),
        GazeError::Exit { code, .. } => format!("gaze failed with exit code {code}"),
        GazeError::Timeout
        | GazeError::Spawn(_)
        | GazeError::Parse(_)
        | GazeError::Incompatible(_) => error.to_string(),
    }
}

/// Rewrites every open pane and the default brains after a brain changed in gaze.
pub fn apply_brain_change(change: &BrainChange, ctx: &mut AppContext) {
    if ctx.has_singleton_model::<AgentWorkspaceModel>() {
        AgentWorkspaceModel::handle(ctx).update(ctx, |model, ctx| {
            let updates: Vec<(SessionId, Vec<BrainName>)> = model
                .iter()
                .filter_map(|(session, binding)| {
                    let brains = change.apply(&binding.brains);
                    (brains != binding.brains).then_some((*session, brains))
                })
                .collect();
            for (session, brains) in updates {
                model.set_brains(session, brains, ctx);
            }
        });
    }
    update_default_brains(ctx, |current| change.apply(current));
}

fn update_default_brains(
    ctx: &mut AppContext,
    update: impl FnOnce(&[BrainName]) -> Vec<BrainName>,
) {
    if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
        return;
    }
    let current = parse_brain_list(AgentWorkspaceSettings::as_ref(ctx).default_brains.value());
    let updated = update(&current);
    if updated == current {
        return;
    }
    let value: Vec<String> = updated.into_iter().map(String::from).collect();
    AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
        report_if_error!(settings.default_brains.set_value(value, ctx));
    });
}

/// Toggles `brain` in the pane's loaded brains.
pub fn toggle_brain(session: SessionId, brain: &BrainName, ctx: &mut AppContext) {
    update_pane_brains(session, ctx, |current| lifecycle::toggle(current, brain));
}

/// Unloads every brain of the pane; the pane is left with no memory.
pub fn unload_all(session: SessionId, ctx: &mut AppContext) {
    update_pane_brains(session, ctx, |_| Vec::new());
}

pub fn set_pane_brains(session: SessionId, brains: &[BrainName], ctx: &mut AppContext) {
    update_pane_brains(session, ctx, |_| brains.to_vec());
}

fn update_pane_brains(
    session: SessionId,
    ctx: &mut AppContext,
    update: impl FnOnce(&[BrainName]) -> Vec<BrainName>,
) {
    if !super::is_enabled()
        || !ctx.has_singleton_model::<AgentWorkspaceModel>()
        || !ctx.has_singleton_model::<BrainsModel>()
    {
        return;
    }
    BrainsModel::handle(ctx).update(ctx, |model, ctx| model.start(ctx));
    AgentWorkspaceModel::handle(ctx).update(ctx, |model, ctx| {
        let Some(current) = model.binding(session).map(|binding| binding.brains.clone()) else {
            return;
        };
        model.set_brains(session, update(&current), ctx);
    });
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
