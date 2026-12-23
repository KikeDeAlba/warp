use warpui::{AppContext, SingletonEntity as _, ViewContext};

use super::BrainsModel;
use crate::agent_workspace::gaze::GazeAvailability;
use crate::agent_workspace::ids::{AccountName, BrainName, SessionId};
use crate::agent_workspace::session::{AgentWorkspaceModel, default_binding};
use crate::menu::{MenuItem, MenuItemFields};
use crate::settings_view::SettingsSection;
use crate::workspace::{Workspace, WorkspaceAction};

pub const BRAINS_SUBMENU_LABEL: &str = "Brains";
pub const NO_MEMORY_SUBTITLE: &str = "No memory";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsTabAction {
    Set {
        session: SessionId,
        brains: Vec<BrainName>,
    },
    OpenSettings,
}

/// Short label of the brains loaded in a pane, for the tab; `None` when it has no memory.
pub fn indicator_label(brains: &[BrainName]) -> Option<String> {
    match brains {
        [] => None,
        [only] => Some(only.to_string()),
        [first, rest @ ..] => Some(format!("{first} +{}", rest.len())),
    }
}

/// Indicator of the brains loaded in a tab's focused pane, or `None` when it has no memory.
pub fn tab_indicator(session: Option<SessionId>, ctx: &AppContext) -> Option<String> {
    if !crate::agent_workspace::is_enabled() || !ctx.has_singleton_model::<AgentWorkspaceModel>() {
        return None;
    }
    let session = session?;
    let binding = AgentWorkspaceModel::as_ref(ctx).binding(session)?;
    if ctx.has_singleton_model::<BrainsModel>()
        && BrainsModel::as_ref(ctx).is_session_file_protected(session)
    {
        return Some(UNREADABLE_BRAINS_FILE_LABEL.to_owned());
    }
    indicator_label(&binding.brains)
}

/// Tab indicator of a pane whose brains file could not be read and was left untouched.
pub const UNREADABLE_BRAINS_FILE_LABEL: &str = "brains file unreadable";

/// Refreshes the cached brain list when it is stale, so the tab menu offers current brains.
pub fn on_tab_menu_opened(ctx: &mut AppContext) {
    if !crate::agent_workspace::is_enabled() || !ctx.has_singleton_model::<BrainsModel>() {
        return;
    }
    BrainsModel::handle(ctx).update(ctx, |model, ctx| model.refresh_brains_if_stale(ctx));
}

fn info_item(label: impl Into<String>) -> MenuItem<WorkspaceAction> {
    MenuItemFields::new(label).with_disabled(true).into_item()
}

pub fn account_label(account: Option<&AccountName>) -> Option<String> {
    account.map(|account| format!("Account: {account}"))
}

pub fn brains_submenu_subtitle(brains: &[BrainName]) -> String {
    indicator_label(brains).unwrap_or_else(|| NO_MEMORY_SUBTITLE.to_owned())
}

pub fn tab_menu_items(
    session: Option<SessionId>,
    ctx: &AppContext,
) -> Vec<MenuItem<WorkspaceAction>> {
    let Some(session) = session else {
        return Vec::new();
    };
    if !ctx.has_singleton_model::<AgentWorkspaceModel>()
        || !ctx.has_singleton_model::<BrainsModel>()
    {
        return Vec::new();
    }
    let binding = AgentWorkspaceModel::as_ref(ctx)
        .binding(session)
        .cloned()
        .unwrap_or_else(|| default_binding(ctx));

    let mut items: Vec<MenuItem<WorkspaceAction>> = account_label(binding.account.as_ref())
        .map(info_item)
        .into_iter()
        .collect();

    match BrainsModel::availability(ctx) {
        GazeAvailability::Missing => items.push(info_item("Brains (gaze not installed)")),
        GazeAvailability::Incompatible { .. } => {
            items.push(info_item("Brains (unsupported gaze version)"))
        }
        GazeAvailability::Unknown | GazeAvailability::Available { .. } => items.push(
            MenuItemFields::new_submenu_with_stacked_label(
                BRAINS_SUBMENU_LABEL.to_owned(),
                brains_submenu_subtitle(&binding.brains),
            )
            .into_item(),
        ),
    }
    items
}

pub fn session_brains(session: SessionId, ctx: &AppContext) -> Vec<BrainName> {
    if !ctx.has_singleton_model::<AgentWorkspaceModel>() {
        return Vec::new();
    }
    AgentWorkspaceModel::as_ref(ctx)
        .binding(session)
        .map(|binding| binding.brains.clone())
        .unwrap_or_default()
}

pub fn handle_tab_action(
    _workspace: &mut Workspace,
    action: &BrainsTabAction,
    ctx: &mut ViewContext<Workspace>,
) {
    match action {
        BrainsTabAction::Set { session, brains } => super::set_pane_brains(*session, brains, ctx),
        BrainsTabAction::OpenSettings => ctx.dispatch_typed_action_deferred(
            WorkspaceAction::ShowSettingsPage(SettingsSection::WorkspaceBrains),
        ),
    }
}

#[cfg(test)]
#[path = "tab_menu_tests.rs"]
mod tests;
