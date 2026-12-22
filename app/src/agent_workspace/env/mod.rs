use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::Path;

use settings::Setting as _;
use warpui::{AppContext, SingletonEntity as _};

use super::ids::{AgentId, BuiltinAgent, SessionId};
use super::paths::WorkspacePaths;
use super::session::{AgentWorkspaceModel, PaneBinding};
use super::settings::{AgentWorkspaceSettings, CustomAgent};

pub const WARP_SESSION_ID_ENV: &str = "WARP_SESSION_ID";
pub const GAZE_BRAINS_FILE_ENV: &str = "GAZE_BRAINS_FILE";
pub const ACCOUNT_DIR_PLACEHOLDER: &str = "{account_dir}";

/// Environment derived for one pane. Session variables always win over caller-supplied values;
/// account and extra variables never replace them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionEnv {
    pub session_vars: BTreeMap<String, String>,
    pub account_vars: BTreeMap<String, String>,
    pub extra_vars: BTreeMap<String, String>,
}

impl SessionEnv {
    pub fn merge_into(&self, env_vars: &mut HashMap<OsString, OsString>) {
        for (key, value) in &self.session_vars {
            env_vars.insert(OsString::from(key), OsString::from(value));
        }
        for (key, value) in self.account_vars.iter().chain(&self.extra_vars) {
            env_vars
                .entry(OsString::from(key))
                .or_insert_with(|| OsString::from(value));
        }
    }
}

/// Builds the environment for `session` from its binding. `account_dir_exists` decides whether
/// the bound account still exists on disk; missing accounts get no account variables.
pub fn build_session_env(
    session: SessionId,
    binding: &PaneBinding,
    paths: &WorkspacePaths,
    custom_agents: &[CustomAgent],
    account_dir_exists: impl Fn(&Path) -> bool,
) -> SessionEnv {
    let mut env = SessionEnv::default();
    env.session_vars
        .insert(WARP_SESSION_ID_ENV.to_owned(), session.to_string());
    env.session_vars.insert(
        GAZE_BRAINS_FILE_ENV.to_owned(),
        paths
            .brain_session_file(session)
            .to_string_lossy()
            .into_owned(),
    );
    env.extra_vars = binding.extra_env.clone();

    let Some(account) = &binding.account else {
        return env;
    };
    let account_dir = paths.account_dir(account);
    if !account_dir_exists(&account_dir) {
        log::warn!("Agent workspace account directory is missing; omitting account variables");
        return env;
    }

    match &binding.agent {
        Some(AgentId::Builtin(agent)) => {
            if let Some((var, subdir)) = agent.account_env() {
                env.account_vars.insert(
                    var.to_owned(),
                    account_dir.join(subdir).to_string_lossy().into_owned(),
                );
            }
        }
        Some(AgentId::Custom(id)) => {
            let account_dir = account_dir.to_string_lossy();
            if let Some(agent) = custom_agents.iter().find(|agent| &agent.id == id) {
                for (key, value) in &agent.account_env {
                    env.account_vars.insert(
                        key.clone(),
                        value.replace(ACCOUNT_DIR_PLACEHOLDER, &account_dir),
                    );
                }
            }
        }
        None => {
            for agent in BuiltinAgent::all() {
                if let Some((var, subdir)) = agent.account_env() {
                    env.account_vars.insert(
                        var.to_owned(),
                        account_dir.join(subdir).to_string_lossy().into_owned(),
                    );
                }
            }
        }
    }
    env
}

/// Adds the agent workspace variables for the pane identified by `pane_uuid`, binding the
/// settings defaults when the pane was not pre-registered.
pub fn apply_session_env(
    env_vars: &mut HashMap<OsString, OsString>,
    pane_uuid: &[u8],
    ctx: &mut AppContext,
) {
    if !super::is_enabled()
        || !ctx.has_singleton_model::<AgentWorkspaceModel>()
        || !ctx.has_singleton_model::<AgentWorkspaceSettings>()
    {
        return;
    }
    let (Some(session), Some(paths)) = (
        SessionId::from_pane_uuid(pane_uuid),
        WorkspacePaths::from_app(),
    ) else {
        return;
    };
    let binding = AgentWorkspaceModel::handle(ctx)
        .update(ctx, |model, ctx| model.binding_or_default(session, ctx));
    let custom_agents = AgentWorkspaceSettings::as_ref(ctx).custom_agents.value();
    build_session_env(session, &binding, &paths, custom_agents, Path::is_dir).merge_into(env_vars);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
