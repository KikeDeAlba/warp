use std::collections::BTreeMap;
use std::path::PathBuf;

use super::LaunchSpec;
use crate::agent_workspace::ids::AccountName;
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

pub fn tab_title(display_name: &str, account: Option<&AccountName>) -> String {
    match account {
        Some(account) => format!("{display_name} — {account}"),
        None => display_name.to_owned(),
    }
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
