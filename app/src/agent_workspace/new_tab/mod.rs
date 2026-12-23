use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use settings::Setting as _;
use warpui::{AppContext, SingletonEntity as _, ViewContext};

use super::accounts::AccountStore;
use super::agents::{AgentRegistry, Launcher};
use super::brains::BrainsModel;
use super::ids::{AccountName, AgentId, BrainName};
use super::session::default_binding;
use super::settings::{AgentWorkspaceSettings, CustomAgent, parse_default_account};
use super::workspace_actions::AgentWorkspaceAction;
use crate::menu::{MenuItem, MenuItemFields};
use crate::pane_group::PanesLayout;
use crate::terminal::session_settings::NewSessionSource;
use crate::ui_components::icons::Icon;
use crate::workspace::{Workspace, WorkspaceAction};

pub mod brains_modal;
pub mod directory;
pub mod launch;

const GLOBAL_ACCOUNT_LABEL: &str = "global";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub agent: AgentId,
    pub account: Option<AccountName>,
    pub brains: Option<Vec<BrainName>>,
    pub cwd: Option<PathBuf>,
}

impl LaunchSpec {
    pub fn new(agent: AgentId, account: Option<AccountName>) -> Self {
        Self {
            agent,
            account,
            brains: None,
            cwd: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChooserEntry {
    pub label: String,
    pub icon: Icon,
    pub spec: LaunchSpec,
}

pub fn chooser_entries(
    launchers: &[Launcher],
    accounts: &[AccountName],
    default_account: Option<&AccountName>,
) -> Vec<ChooserEntry> {
    let ordered_accounts = accounts_default_first(accounts, default_account);
    let mut entries = Vec::new();
    for launcher in launchers {
        let icon = launcher_icon(&launcher.id);
        if !launcher.supports_accounts || ordered_accounts.is_empty() {
            entries.push(ChooserEntry {
                label: launcher.display_name.clone(),
                icon,
                spec: LaunchSpec::new(launcher.id.clone(), None),
            });
            continue;
        }
        for account in &ordered_accounts {
            entries.push(ChooserEntry {
                label: format!("{} — {}", launcher.display_name, account),
                icon,
                spec: LaunchSpec::new(launcher.id.clone(), Some((*account).clone())),
            });
        }
        entries.push(ChooserEntry {
            label: format!("{} — {GLOBAL_ACCOUNT_LABEL}", launcher.display_name),
            icon,
            spec: LaunchSpec::new(launcher.id.clone(), None),
        });
    }
    entries
}

fn accounts_default_first<'a>(
    accounts: &'a [AccountName],
    default_account: Option<&AccountName>,
) -> Vec<&'a AccountName> {
    let (mut ordered, others): (Vec<_>, Vec<_>) = accounts
        .iter()
        .partition(|account| Some(*account) == default_account);
    ordered.extend(others);
    ordered
}

fn launcher_icon(agent: &AgentId) -> Icon {
    match agent {
        AgentId::Builtin(agent) => agent.cli_agent().icon().unwrap_or(Icon::Terminal),
        AgentId::Custom(_) => Icon::Terminal,
    }
}

pub fn custom_agent_env(
    agent: &AgentId,
    custom_agents: &[CustomAgent],
) -> BTreeMap<String, String> {
    match agent {
        AgentId::Custom(id) => custom_agents
            .iter()
            .find(|custom| &custom.id == id)
            .map(|custom| custom.env.clone())
            .unwrap_or_default(),
        AgentId::Builtin(_) => BTreeMap::new(),
    }
}

pub fn menu_items(ctx: &AppContext) -> Vec<MenuItem<WorkspaceAction>> {
    if !ctx.has_singleton_model::<AgentRegistry>()
        || !ctx.has_singleton_model::<AccountStore>()
        || !ctx.has_singleton_model::<AgentWorkspaceSettings>()
    {
        return Vec::new();
    }
    let launchers = AgentRegistry::as_ref(ctx).launchers(ctx);
    let accounts: Vec<AccountName> = AccountStore::as_ref(ctx)
        .accounts()
        .iter()
        .map(|account| account.name.clone())
        .collect();
    let default_account =
        parse_default_account(AgentWorkspaceSettings::as_ref(ctx).default_account.value());
    chooser_entries(&launchers, &accounts, default_account.as_ref())
        .into_iter()
        .map(|entry| {
            MenuItemFields::new(entry.label)
                .with_on_select_action(WorkspaceAction::AgentWorkspace(
                    AgentWorkspaceAction::ChooseBrainsAndLaunch(entry.spec),
                ))
                .with_icon(entry.icon)
                .into_item()
        })
        .collect()
}

pub fn open_chooser(workspace: &mut Workspace, ctx: &mut ViewContext<Workspace>) {
    workspace.toggle_tab_configs_menu(ctx);
}

pub fn should_open_launch_modal(
    spec: &LaunchSpec,
    offers_brains: bool,
    ask_directory: bool,
) -> bool {
    (spec.brains.is_none() && offers_brains) || (spec.cwd.is_none() && ask_directory)
}

pub fn choose_brains_and_launch(
    workspace: &mut Workspace,
    spec: &LaunchSpec,
    ctx: &mut ViewContext<Workspace>,
) {
    let known = if ctx.has_singleton_model::<BrainsModel>() {
        BrainsModel::as_ref(ctx).brains().to_vec()
    } else {
        Vec::new()
    };
    let defaults = default_binding(ctx).brains;
    let offers_brains = spec.brains.is_none() && !(known.is_empty() && defaults.is_empty());
    let ask_directory = spec.cwd.is_none()
        && ctx.has_singleton_model::<AgentWorkspaceSettings>()
        && *AgentWorkspaceSettings::as_ref(ctx)
            .launch_ask_directory
            .value();
    if !should_open_launch_modal(spec, offers_brains, ask_directory) {
        handle(workspace, spec, ctx);
        return;
    }
    let request = brains_modal::LaunchRequest {
        spec: spec.clone(),
        known: if offers_brains { known } else { Vec::new() },
        defaults: if offers_brains { defaults } else { Vec::new() },
        offers_brains,
        ask_directory,
    };
    workspace.open_agent_workspace_brains_modal(request, ctx);
}

pub fn handle(workspace: &mut Workspace, spec: &LaunchSpec, ctx: &mut ViewContext<Workspace>) {
    if !ctx.has_singleton_model::<AgentRegistry>()
        || !ctx.has_singleton_model::<AgentWorkspaceSettings>()
    {
        return;
    }
    let Some(launcher) = AgentRegistry::as_ref(ctx)
        .launchers(ctx)
        .into_iter()
        .find(|launcher| launcher.id == spec.agent)
    else {
        log::warn!(
            "Agent workspace launcher is no longer available: {}",
            spec.agent
        );
        return;
    };
    let extra_env = custom_agent_env(
        &spec.agent,
        AgentWorkspaceSettings::as_ref(ctx).custom_agents.value(),
    );
    let cwd = workspace.get_new_tab_startup_directory(
        NewSessionSource::Tab,
        Some(ctx.window_id()),
        None,
        ctx,
    );
    let template = launch::pane_template(&launcher.command, spec, cwd, extra_env);
    let title = launch::tab_title(&launcher.display_name, spec.account.as_ref());
    workspace.add_tab_with_pane_layout(
        PanesLayout::Template(template),
        Arc::new(HashMap::new()),
        Some(title),
        ctx,
    );
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
