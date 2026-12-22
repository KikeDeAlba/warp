//! Agent workspace: per-pane agent accounts and gaze brains, the new-tab agent chooser, and rules
//! and subagents synced to every agent CLI. See `specs/agent-workspace/`.

use warp_core::features::FeatureFlag;
use warpui::AppContext;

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

/// Registers the agent workspace singleton models. They stay inert while the feature is off.
pub fn init(ctx: &mut AppContext) {
    ctx.add_singleton_model(|_| session::AgentWorkspaceModel::new());
    ctx.add_singleton_model(|_| gaze::GazeClient::new());
    ctx.add_singleton_model(|_| accounts::AccountStore::new());
    ctx.add_singleton_model(|_| agents::AgentRegistry::new());
    ctx.add_singleton_model(|_| rules::RulesSync::new());
    ctx.add_singleton_model(|_| subagents::SubagentSync::new());
    ctx.add_singleton_model(|_| brains::BrainsModel::new());
}
