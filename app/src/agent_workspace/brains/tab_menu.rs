use warpui::{AppContext, SingletonEntity as _, ViewContext};

use super::BrainsModel;
use crate::agent_workspace::gaze::GazeAvailability;
use crate::agent_workspace::gaze::types::Brain;
use crate::agent_workspace::ids::{BrainName, SessionId};
use crate::agent_workspace::session::{AgentWorkspaceModel, default_binding};
use crate::agent_workspace::workspace_actions::AgentWorkspaceAction;
use crate::menu::{MenuItem, MenuItemFields};
use crate::settings_view::SettingsSection;
use crate::ui_components::icons::Icon;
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

/// One brain row of the tab menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainMenuEntry {
    pub brain: BrainName,
    pub loaded: bool,
}

/// Brains offered in the tab menu: every known brain in gaze's order, then loaded brains gaze
/// did not list (so they can still be unloaded).
pub fn brain_menu_entries(known: &[Brain], loaded: &[BrainName]) -> Vec<BrainMenuEntry> {
    let mut entries: Vec<BrainMenuEntry> = known
        .iter()
        .filter_map(|brain| BrainName::new(brain.name.as_str()).ok())
        .map(|brain| BrainMenuEntry {
            loaded: loaded.contains(&brain),
            brain,
        })
        .collect();
    for brain in loaded {
        if !entries.iter().any(|entry| &entry.brain == brain) {
            entries.push(BrainMenuEntry {
                brain: brain.clone(),
                loaded: true,
            });
        }
    }
    entries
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

fn brains_action(action: BrainsTabAction) -> WorkspaceAction {
    WorkspaceAction::AgentWorkspace(AgentWorkspaceAction::Brains(action))
}

fn info_item(label: impl Into<String>) -> MenuItem<WorkspaceAction> {
    MenuItemFields::new(label).with_disabled(true).into_item()
}

/// Account and brains entries of the tab context menu for the tab's focused pane.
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

    let account = binding
        .account
        .as_ref()
        .map_or_else(|| "global".to_owned(), ToString::to_string);
    let mut items = vec![info_item(format!("Account: {account}"))];

    match BrainsModel::availability(ctx) {
        GazeAvailability::Missing => {
            items.push(info_item("Brains (gaze not installed)"));
            return items;
        }
        GazeAvailability::Incompatible { .. } => {
            items.push(info_item("Brains (unsupported gaze version)"));
            return items;
        }
        GazeAvailability::Unknown | GazeAvailability::Available { .. } => {}
    }

    items.push(MenuItem::Header {
        fields: MenuItemFields::new("Brains"),
        clickable: false,
        right_side_fields: None,
    });
    let entries = brain_menu_entries(BrainsModel::as_ref(ctx).brains(), &binding.brains);
    if entries.is_empty() {
        items.push(info_item("No brains yet"));
    }
    for entry in entries {
        let fields = MenuItemFields::new(entry.brain.to_string()).with_on_select_action(
            brains_action(BrainsTabAction::Toggle {
                session,
                brain: entry.brain,
            }),
        );
        let fields = if entry.loaded {
            fields.with_icon(Icon::Check)
        } else {
            fields.with_indent()
        };
        items.push(fields.into_item());
    }
    items.push(
        MenuItemFields::new("Unload all")
            .with_on_select_action(brains_action(BrainsTabAction::UnloadAll { session }))
            .with_disabled(binding.brains.is_empty())
            .into_item(),
    );
    items.push(
        MenuItemFields::new("Manage brains…")
            .with_on_select_action(brains_action(BrainsTabAction::OpenSettings))
            .into_item(),
    );
    items
}

pub fn handle_tab_action(
    _workspace: &mut Workspace,
    action: &BrainsTabAction,
    ctx: &mut ViewContext<Workspace>,
) {
    match action {
        BrainsTabAction::Toggle { session, brain } => super::toggle_brain(*session, brain, ctx),
        BrainsTabAction::UnloadAll { session } => super::unload_all(*session, ctx),
        BrainsTabAction::OpenSettings => ctx.dispatch_typed_action_deferred(
            WorkspaceAction::ShowSettingsPage(SettingsSection::WorkspaceBrains),
        ),
    }
}

#[cfg(test)]
#[path = "tab_menu_tests.rs"]
mod tests;
