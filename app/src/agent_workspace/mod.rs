//! Agent workspace: per-pane agent accounts and gaze brains, the new-tab agent chooser, and rules
//! and subagents synced to every agent CLI. See `specs/agent-workspace/`.

use warp_core::features::FeatureFlag;
use warpui::{AppContext, SingletonEntity as _};

pub mod accounts;
pub mod agents;
pub mod brains;
pub mod env;
pub mod fs_util;
pub mod gaze;
pub mod ids;
pub mod new_tab;
pub mod paths;
pub mod rules;
pub mod session;
pub mod settings;
pub mod subagents;
pub mod workspace_actions;

pub fn is_enabled() -> bool {
    FeatureFlag::AgentWorkspace.is_enabled()
}

/// When the feature is on, registers the agent workspace singleton models and key bindings,
/// loads accounts, detects agents, starts the rules and subagents sync and the brains session
/// writer. With the feature off nothing is registered; every caller checks for the models. Call
/// after `LocalShellState` is registered so detection and gaze use the interactive shell PATH.
pub fn init(ctx: &mut AppContext) {
    if !is_enabled() {
        return;
    }
    ctx.add_singleton_model(|_| session::AgentWorkspaceModel::new());
    ctx.add_singleton_model(|_| gaze::GazeClient::new());
    ctx.add_singleton_model(|_| accounts::AccountStore::new());
    ctx.add_singleton_model(|_| agents::AgentRegistry::new());
    ctx.add_singleton_model(|_| rules::RulesSync::new());
    ctx.add_singleton_model(|_| subagents::SubagentSync::new());
    ctx.add_singleton_model(|_| brains::BrainsModel::new());
    new_tab::brains_modal::init(ctx);
    brains::picker::init(ctx);
    new_tab::keybindings::init(ctx);
    accounts::AccountStore::handle(ctx).update(ctx, |store, ctx| store.ensure_loaded(ctx));
    agents::AgentRegistry::handle(ctx).update(ctx, |registry, ctx| registry.ensure_detected(ctx));
    rules::RulesSync::handle(ctx).update(ctx, |sync, ctx| sync.start(ctx));
    subagents::SubagentSync::handle(ctx).update(ctx, |sync, ctx| sync.start(ctx));
    brains::lifecycle::start(ctx);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
