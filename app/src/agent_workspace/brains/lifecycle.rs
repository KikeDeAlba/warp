use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use warpui::{AppContext, SingletonEntity as _};

use super::BrainsModel;
use super::session_file::{self, SessionFileRead};
use crate::agent_workspace::ids::{AccountName, AgentId, BrainName, SessionId};
use crate::agent_workspace::paths::WorkspacePaths;
use crate::agent_workspace::session::{AgentWorkspaceModel, PaneBinding};
use crate::app_state::{AppState, LeafContents, PaneNodeSnapshot};

/// Version of [`PaneWorkspaceSnapshot`] stored in `terminal_panes.agent_workspace`.
pub const PANE_SNAPSHOT_VERSION: u32 = 1;

/// Persisted binding of a terminal pane.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneWorkspaceSnapshot {
    pub version: u32,
    #[serde(default)]
    pub account: Option<AccountName>,
    #[serde(default)]
    pub agent: Option<AgentId>,
    #[serde(default)]
    pub brains: Vec<BrainName>,
    /// Static environment of a custom agent, stored as entered by the user.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_env: BTreeMap<String, String>,
}

impl PaneWorkspaceSnapshot {
    pub fn from_binding(binding: &PaneBinding) -> Self {
        Self {
            version: PANE_SNAPSHOT_VERSION,
            account: binding.account.clone(),
            agent: binding.agent.clone(),
            brains: binding.brains.clone(),
            extra_env: binding.extra_env.clone(),
        }
    }

    pub fn to_json(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    /// Parses a stored snapshot; malformed JSON and unknown versions yield `None`.
    pub fn parse(json: &str) -> Option<Self> {
        let snapshot: Self = serde_json::from_str(json).ok()?;
        (snapshot.version == PANE_SNAPSHOT_VERSION).then_some(snapshot)
    }
}

/// A change made to a brain in gaze that open panes must follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainChange {
    Renamed { from: BrainName, to: BrainName },
    Removed(BrainName),
    Merged { from: BrainName, into: BrainName },
}

impl BrainChange {
    /// Returns `brains` after the change: renames and merges replace the brain in place
    /// (dropping the duplicate), removals drop it.
    pub fn apply(&self, brains: &[BrainName]) -> Vec<BrainName> {
        let mut result: Vec<BrainName> = Vec::with_capacity(brains.len());
        for brain in brains {
            let replacement = match self {
                BrainChange::Renamed { from, to } if brain == from => Some(to),
                BrainChange::Merged { from, into } if brain == from => Some(into),
                BrainChange::Removed(name) if brain == name => None,
                _ => Some(brain),
            };
            if let Some(replacement) = replacement
                && !result.contains(replacement)
            {
                result.push(replacement.clone());
            }
        }
        result
    }
}

/// Loads `brain` if it is not loaded, unloads it otherwise. Loading appends.
pub fn toggle(brains: &[BrainName], brain: &BrainName) -> Vec<BrainName> {
    if brains.contains(brain) {
        brains
            .iter()
            .filter(|loaded| *loaded != brain)
            .cloned()
            .collect()
    } else {
        let mut brains = brains.to_vec();
        brains.push(brain.clone());
        brains
    }
}

/// Brains of a restored pane: a valid brains file wins (it may be newer than the last
/// snapshot); without a file the snapshot's list is used; an invalid file means no brains.
pub fn restored_brains(
    file: SessionFileRead,
    snapshot: Option<&PaneWorkspaceSnapshot>,
) -> Vec<BrainName> {
    match file {
        SessionFileRead::Valid(brains) => brains,
        SessionFileRead::Missing => snapshot
            .map(|snapshot| snapshot.brains.clone())
            .unwrap_or_default(),
        SessionFileRead::Invalid => Vec::new(),
    }
}

/// Binding of a restored pane from its persisted snapshot column and its brains file.
pub fn restored_binding(stored: Option<&str>, file: SessionFileRead) -> PaneBinding {
    let snapshot = stored.and_then(|json| {
        let snapshot = PaneWorkspaceSnapshot::parse(json);
        if snapshot.is_none() {
            log::warn!("Ignoring an invalid agent workspace pane snapshot");
        }
        snapshot
    });
    if file == SessionFileRead::Invalid {
        log::warn!("Ignoring an invalid brains session file of a restored pane");
    }
    let brains = restored_brains(file, snapshot.as_ref());
    let (account, agent, extra_env) = snapshot
        .map(|snapshot| (snapshot.account, snapshot.agent, snapshot.extra_env))
        .unwrap_or_default();
    PaneBinding {
        account,
        agent,
        brains,
        extra_env,
    }
}

/// Session ids of every terminal pane in a restored app state.
pub fn restored_session_ids(app_state: &AppState) -> HashSet<SessionId> {
    let mut sessions = HashSet::new();
    for window in &app_state.windows {
        for tab in &window.tabs {
            collect_session_ids(&tab.root, &mut sessions);
        }
    }
    sessions
}

fn collect_session_ids(node: &PaneNodeSnapshot, sessions: &mut HashSet<SessionId>) {
    match node {
        PaneNodeSnapshot::Branch(branch) => {
            for (_, child) in &branch.children {
                collect_session_ids(child, sessions);
            }
        }
        PaneNodeSnapshot::Leaf(leaf) => {
            if let LeafContents::Terminal(terminal) = &leaf.contents
                && let Some(session) = SessionId::from_pane_uuid(&terminal.uuid)
            {
                sessions.insert(session);
            }
        }
    }
}

fn is_active(ctx: &AppContext) -> bool {
    crate::agent_workspace::is_enabled()
        && ctx.has_singleton_model::<AgentWorkspaceModel>()
        && ctx.has_singleton_model::<BrainsModel>()
}

/// Snapshot column of restored panes, kept verbatim so a pane without a live binding (feature
/// off, or not bound yet) saves the value it was restored with instead of `NULL`.
static RESTORED_SNAPSHOTS: LazyLock<Mutex<HashMap<Vec<u8>, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn preserve_restored_snapshot(pane_uuid: &[u8], stored: Option<&str>) {
    let Ok(mut snapshots) = RESTORED_SNAPSHOTS.lock() else {
        return;
    };
    match stored {
        Some(stored) => {
            snapshots.insert(pane_uuid.to_vec(), stored.to_owned());
        }
        None => {
            snapshots.remove(pane_uuid);
        }
    }
}

fn restored_snapshot(pane_uuid: &[u8]) -> Option<String> {
    RESTORED_SNAPSHOTS
        .lock()
        .ok()
        .and_then(|snapshots| snapshots.get(pane_uuid).cloned())
}

fn forget_restored_snapshot(pane_uuid: &[u8]) {
    if let Ok(mut snapshots) = RESTORED_SNAPSHOTS.lock() {
        snapshots.remove(pane_uuid);
    }
}

/// Binds a pane being restored before its session is created, so its environment and brains
/// file follow the persisted binding. A brains file Warp cannot read (malformed or from a newer
/// version) is left untouched: the pane starts without brains and is flagged until the user
/// picks brains for it.
pub fn restore_pane_binding(pane_uuid: &[u8], stored: Option<&str>, ctx: &mut AppContext) {
    preserve_restored_snapshot(pane_uuid, stored);
    if !is_active(ctx) {
        return;
    }
    let (Some(session), Some(paths)) = (
        SessionId::from_pane_uuid(pane_uuid),
        WorkspacePaths::from_app(),
    ) else {
        return;
    };
    BrainsModel::handle(ctx).update(ctx, |model, ctx| model.start(ctx));
    let file = session_file::read(&paths.brain_session_file(session));
    let unreadable = file == SessionFileRead::Invalid;
    let binding = restored_binding(stored, file);
    if unreadable {
        BrainsModel::handle(ctx).update(ctx, |model, _| model.protect_session_file(session));
    }
    AgentWorkspaceModel::handle(ctx).update(ctx, |model, ctx| model.bind(session, binding, ctx));
}

/// Serialized binding of a pane for its snapshot. Without a live binding (or with the feature
/// off) the value the pane was restored with is kept.
pub fn pane_snapshot_json(pane_uuid: &[u8], ctx: &AppContext) -> Option<String> {
    let live = (crate::agent_workspace::is_enabled()
        && ctx.has_singleton_model::<AgentWorkspaceModel>())
    .then(|| SessionId::from_pane_uuid(pane_uuid))
    .flatten()
    .and_then(|session| AgentWorkspaceModel::as_ref(ctx).binding(session).cloned());
    match live {
        Some(binding) => PaneWorkspaceSnapshot::from_binding(&binding).to_json(),
        None => restored_snapshot(pane_uuid),
    }
}

/// Forgets a permanently closed pane; its brains file is deleted.
pub fn on_pane_closed(pane_uuid: &[u8], ctx: &mut AppContext) {
    forget_restored_snapshot(pane_uuid);
    if !is_active(ctx) {
        return;
    }
    let Some(session) = SessionId::from_pane_uuid(pane_uuid) else {
        return;
    };
    AgentWorkspaceModel::handle(ctx).update(ctx, |model, ctx| model.unbind(session, ctx));
}

/// Starts writing brains files. Call before any pane is created at launch.
pub fn start(ctx: &mut AppContext) {
    if is_active(ctx) {
        BrainsModel::handle(ctx).update(ctx, |model, ctx| model.start(ctx));
    }
}

/// After a snapshot was restored, deletes brains files of panes that no longer exist. Without a
/// restored snapshot nothing is known to be stale.
pub fn on_startup(app_state: Option<&AppState>, ctx: &mut AppContext) {
    if !is_active(ctx) {
        return;
    }
    BrainsModel::handle(ctx).update(ctx, |model, ctx| model.start(ctx));
    let Some(app_state) = app_state else {
        return;
    };
    let mut keep = restored_session_ids(app_state);
    keep.extend(
        AgentWorkspaceModel::as_ref(ctx)
            .iter()
            .map(|(session, _)| *session),
    );
    BrainsModel::as_ref(ctx).collect_garbage(keep);
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
