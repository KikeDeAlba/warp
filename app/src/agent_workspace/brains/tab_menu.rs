use warpui::{AppContext, ViewContext};

use crate::agent_workspace::ids::{BrainName, SessionId};
use crate::menu::MenuItem;
use crate::workspace::{Workspace, WorkspaceAction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsTabAction {
    Toggle {
        session: SessionId,
        brain: BrainName,
    },
    UnloadAll {
        session: SessionId,
    },
    OpenSettings,
}

/// Account and brains entries of the tab context menu for the tab's focused pane.
pub fn tab_menu_items(
    _session: Option<SessionId>,
    _ctx: &AppContext,
) -> Vec<MenuItem<WorkspaceAction>> {
    Vec::new()
}

pub fn handle_tab_action(
    _workspace: &mut Workspace,
    _action: &BrainsTabAction,
    _ctx: &mut ViewContext<Workspace>,
) {
}
