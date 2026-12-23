use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use settings::Setting as _;
use warpui::fonts::Properties;
use warpui::{AppContext, SingletonEntity as _, ViewContext};

use super::accounts::{Account, AccountStore};
use super::agents::{AgentRegistry, Launcher};
use super::brains::BrainsModel;
use super::ids::{AccountName, AgentId, BrainName, BuiltinAgent};
use super::session::default_binding;
use super::settings::{AgentWorkspaceSettings, CustomAgent};
use super::workspace_actions::AgentWorkspaceAction;
use crate::menu::{MenuItem, MenuItemFields};
use crate::pane_group::PanesLayout;
use crate::terminal::session_settings::NewSessionSource;
use crate::ui_components::icons::Icon;
use crate::view_components::DismissibleToast;
use crate::workspace::{ToastStack, Workspace, WorkspaceAction};

pub mod brains_modal;
pub mod directory;
pub mod keybindings;
pub mod launch;

pub const NO_ACCOUNT_LABEL: &str = "no account";
pub const DEFAULT_ACCOUNT_LABEL: &str = "default";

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
pub struct AccountChoice {
    pub account: AccountName,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChooserEntry {
    pub label: String,
    pub icon: Icon,
    pub spec: LaunchSpec,
    pub accounts: Vec<AccountChoice>,
    pub no_account: bool,
}

impl ChooserEntry {
    pub fn has_submenu(&self) -> bool {
        self.accounts.len() > 1
    }
}

pub fn account_fits(agent: &AgentId, account: &Account) -> bool {
    match agent {
        AgentId::Builtin(BuiltinAgent::Claude) => account.has_claude,
        AgentId::Builtin(BuiltinAgent::Codex) => account.has_codex,
        AgentId::Builtin(_) => false,
        AgentId::Custom(_) => true,
    }
}

pub fn account_choices(
    launcher: &Launcher,
    accounts: &[Account],
    default_account: Option<&AccountName>,
) -> Vec<AccountChoice> {
    if !launcher.supports_accounts {
        return Vec::new();
    }
    let (mut ordered, others): (Vec<&Account>, Vec<&Account>) = accounts
        .iter()
        .filter(|account| account_fits(&launcher.id, account))
        .partition(|account| Some(&account.name) == default_account);
    ordered.extend(others);
    ordered
        .into_iter()
        .map(|account| AccountChoice {
            account: account.name.clone(),
            is_default: Some(&account.name) == default_account,
        })
        .collect()
}

pub fn click_account(choices: &[AccountChoice], has_default: bool) -> Option<AccountName> {
    match choices {
        [only] => Some(only.account.clone()),
        _ => choices
            .iter()
            .find(|choice| choice.is_default)
            .or_else(|| choices.first().filter(|_| has_default))
            .map(|choice| choice.account.clone()),
    }
}

pub fn chooser_entry(
    launcher: &Launcher,
    accounts: &[Account],
    default_account: Option<&AccountName>,
) -> ChooserEntry {
    let choices = account_choices(launcher, accounts, default_account);
    let account = click_account(&choices, default_account.is_some());
    ChooserEntry {
        label: launcher.display_name.clone(),
        icon: launcher_icon(&launcher.id),
        no_account: launcher.supports_accounts && account.is_none(),
        spec: LaunchSpec::new(launcher.id.clone(), account),
        accounts: choices,
    }
}

pub fn chooser_entries(
    launchers: &[Launcher],
    accounts: &[Account],
    default_account: Option<&AccountName>,
) -> Vec<ChooserEntry> {
    launchers
        .iter()
        .map(|launcher| chooser_entry(launcher, accounts, default_account))
        .collect()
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

fn is_ready(ctx: &AppContext) -> bool {
    ctx.has_singleton_model::<AgentRegistry>()
        && ctx.has_singleton_model::<AccountStore>()
        && ctx.has_singleton_model::<AgentWorkspaceSettings>()
}

fn entry_for(launcher: &Launcher, ctx: &AppContext) -> ChooserEntry {
    let store = AccountStore::as_ref(ctx);
    let default_account = store.default_account(ctx);
    chooser_entry(launcher, store.accounts(), default_account.as_ref())
}

pub fn menu_items(ctx: &AppContext) -> Vec<MenuItem<WorkspaceAction>> {
    if !is_ready(ctx) {
        return Vec::new();
    }
    AgentRegistry::as_ref(ctx)
        .launchers(ctx)
        .iter()
        .map(|launcher| entry_for(launcher, ctx))
        .map(|entry| {
            let fields = if entry.has_submenu() {
                MenuItemFields::new_submenu(entry.label)
            } else if entry.no_account {
                MenuItemFields::new(entry.label)
                    .with_right_side_label(NO_ACCOUNT_LABEL, Properties::default())
            } else {
                MenuItemFields::new(entry.label)
            };
            fields
                .with_on_select_action(WorkspaceAction::AgentWorkspace(
                    AgentWorkspaceAction::ChooseBrainsAndLaunch(entry.spec),
                ))
                .with_icon(entry.icon)
                .into_item()
        })
        .collect()
}

pub fn submenu_account_choices(agent: &AgentId, ctx: &AppContext) -> Vec<AccountChoice> {
    if !is_ready(ctx) {
        return Vec::new();
    }
    let Some(launcher) = AgentRegistry::as_ref(ctx).launcher_for(agent, ctx) else {
        return Vec::new();
    };
    let entry = entry_for(&launcher, ctx);
    if entry.has_submenu() {
        entry.accounts
    } else {
        Vec::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewTabTarget {
    Builtin(BuiltinAgent),
    Default,
}

pub fn spec_for_target(target: NewTabTarget, ctx: &AppContext) -> Option<LaunchSpec> {
    if !is_ready(ctx) {
        return None;
    }
    let registry = AgentRegistry::as_ref(ctx);
    let launcher = match target {
        NewTabTarget::Builtin(agent) => registry.launcher_for(&AgentId::Builtin(agent), ctx),
        NewTabTarget::Default => registry.launchers(ctx).into_iter().next(),
    }?;
    Some(entry_for(&launcher, ctx).spec)
}

pub fn new_tab_for(
    workspace: &mut Workspace,
    target: NewTabTarget,
    ctx: &mut ViewContext<Workspace>,
) {
    match spec_for_target(target, ctx) {
        Some(spec) => choose_brains_and_launch(workspace, &spec, ctx),
        None => log::warn!("No agent workspace launcher is available for {target:?}"),
    }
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
        defaults: if offers_brains { defaults } else { Vec::new() },
        offers_brains,
        ask_directory,
        directory: None,
        completion: None,
    };
    workspace.open_agent_workspace_brains_modal(request, ctx);
}

pub fn handle(workspace: &mut Workspace, spec: &LaunchSpec, ctx: &mut ViewContext<Workspace>) {
    if !ctx.has_singleton_model::<AgentRegistry>()
        || !ctx.has_singleton_model::<AgentWorkspaceSettings>()
    {
        return;
    }
    let Some(launcher) = AgentRegistry::as_ref(ctx).launcher_for(&spec.agent, ctx) else {
        log::warn!(
            "Agent workspace launcher is no longer available: {}",
            spec.agent
        );
        return;
    };
    let settings = AgentWorkspaceSettings::as_ref(ctx);
    let extra_env = custom_agent_env(&spec.agent, settings.custom_agents.value());
    let args = match launch::launch_args(
        &spec.agent,
        settings.skip_permissions.value(),
        settings.extra_args.value(),
    ) {
        Ok(args) => args,
        Err(message) => {
            log::warn!(
                "Not launching agent {}: unparsable extra arguments",
                spec.agent
            );
            let window_id = ctx.window_id();
            ToastStack::handle(ctx).update(ctx, |stack, ctx| {
                stack.add_ephemeral_toast(DismissibleToast::error(message), window_id, ctx);
            });
            return;
        }
    };
    let command = launch::command_line(&launcher.command, &args);
    let cwd = workspace.get_new_tab_startup_directory(
        NewSessionSource::Tab,
        Some(ctx.window_id()),
        None,
        ctx,
    );
    let template = launch::pane_template(&command, spec, cwd, extra_env);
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
