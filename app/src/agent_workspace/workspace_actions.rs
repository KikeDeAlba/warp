use warpui::ViewContext;

use super::{brains, new_tab};
use crate::workspace::Workspace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentWorkspaceAction {
    NewTab(new_tab::LaunchSpec),
    ChooseBrainsAndLaunch(new_tab::LaunchSpec),
    NewTabFor(new_tab::NewTabTarget),
    Brains(brains::BrainsTabAction),
}

pub fn handle(
    workspace: &mut Workspace,
    action: &AgentWorkspaceAction,
    ctx: &mut ViewContext<Workspace>,
) {
    if !super::is_enabled() {
        return;
    }
    match action {
        AgentWorkspaceAction::NewTab(spec) => new_tab::handle(workspace, spec, ctx),
        AgentWorkspaceAction::ChooseBrainsAndLaunch(spec) => {
            new_tab::choose_brains_and_launch(workspace, spec, ctx)
        }
        AgentWorkspaceAction::NewTabFor(target) => new_tab::new_tab_for(workspace, *target, ctx),
        AgentWorkspaceAction::Brains(action) => brains::handle_tab_action(workspace, action, ctx),
    }
}
