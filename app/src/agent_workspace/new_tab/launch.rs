use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use super::LaunchSpec;
use crate::agent_workspace::agents::skip_permissions_enabled;
use crate::agent_workspace::ids::{AccountName, AgentId};
use crate::agent_workspace::session::PaneWorkspaceSpec;
use crate::launch_configs::launch_config::{CommandTemplate, PaneMode, PaneTemplateType};

pub fn pane_template(
    command: &str,
    spec: &LaunchSpec,
    cwd: Option<PathBuf>,
    extra_env: BTreeMap<String, String>,
) -> PaneTemplateType {
    PaneTemplateType::PaneTemplate {
        cwd: spec.cwd.clone().or(cwd).unwrap_or_default(),
        commands: vec![CommandTemplate {
            exec: command.to_owned(),
        }],
        is_focused: Some(true),
        pane_mode: PaneMode::Terminal,
        shell: None,
        workspace: Some(PaneWorkspaceSpec {
            account: spec.account.clone(),
            agent: Some(spec.agent.clone()),
            brains: spec.brains.clone(),
            extra_env,
        }),
    }
}

pub fn launch_args(
    agent: &AgentId,
    skip_permissions: &HashMap<String, bool>,
    extra_args: &HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let key = agent.to_string();
    let mut args = Vec::new();
    if let AgentId::Builtin(builtin) = agent
        && skip_permissions_enabled(skip_permissions, agent)
        && let Some(flag) = builtin.skip_permissions_flag()
    {
        args.push(flag.to_owned());
    }
    if let Some(extra) = extra_args.get(&key) {
        let words = shell_words::split(extra).map_err(|err| {
            format!("Could not launch {key}: its extra arguments are not valid ({err}). Fix them in Settings > Agents.")
        })?;
        args.extend(words);
    }
    Ok(args)
}

pub fn command_line(command: &str, args: &[String]) -> String {
    if args.is_empty() {
        return command.to_owned();
    }
    let quoted = args
        .iter()
        .map(|arg| shell_words::quote(arg).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    format!("{command} {quoted}")
}

pub fn tab_title(display_name: &str, account: Option<&AccountName>) -> String {
    match account {
        Some(account) => format!("{display_name} — {account}"),
        None => display_name.to_owned(),
    }
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
