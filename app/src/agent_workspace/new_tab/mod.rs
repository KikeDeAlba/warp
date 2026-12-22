use warpui::{AppContext, ViewContext};

use super::ids::{AccountName, AgentId};
use crate::menu::MenuItem;
use crate::workspace::{Workspace, WorkspaceAction};

pub mod launch;

/// What to open from the new-tab chooser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub agent: AgentId,
    pub account: Option<AccountName>,
}

/// Agent entries of the new-session menu, inserted right after Terminal.
pub fn menu_items(_ctx: &AppContext) -> Vec<MenuItem<WorkspaceAction>> {
    Vec::new()
}

/// Opens the new-session menu from the keyboard with Terminal selected.
pub fn open_chooser(workspace: &mut Workspace, ctx: &mut ViewContext<Workspace>) {
    workspace.toggle_tab_configs_menu(ctx);
}

pub fn handle(_workspace: &mut Workspace, _spec: &LaunchSpec, _ctx: &mut ViewContext<Workspace>) {}
