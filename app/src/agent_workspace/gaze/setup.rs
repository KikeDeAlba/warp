use std::path::Path;

use futures::future::BoxFuture;
use warpui::AppContext;

use super::types::SetupResult;
use super::{GazeClient, GazeError};
use crate::agent_workspace::accounts::SetupStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetupAgent {
    Claude,
    Codex,
}

impl SetupAgent {
    pub const ALL: [SetupAgent; 2] = [SetupAgent::Claude, SetupAgent::Codex];

    pub fn as_arg(self) -> &'static str {
        match self {
            SetupAgent::Claude => "claude",
            SetupAgent::Codex => "codex",
        }
    }

    pub fn account_subdir(self) -> &'static str {
        self.as_arg()
    }
}

pub fn setup_args(agent: SetupAgent, config_dir: &Path) -> Vec<String> {
    vec![
        "setup".to_owned(),
        "--agent".to_owned(),
        agent.as_arg().to_owned(),
        "--config-dir".to_owned(),
        config_dir.to_string_lossy().into_owned(),
    ]
}

pub fn setup(
    client: &GazeClient,
    agent: SetupAgent,
    config_dir: &Path,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<SetupResult, GazeError>> {
    client.run(setup_args(agent, config_dir), ctx)
}

pub fn setup_status(results: &[(SetupAgent, Result<SetupResult, GazeError>)]) -> SetupStatus {
    if results
        .iter()
        .any(|(_, result)| matches!(result, Err(GazeError::Missing)))
    {
        return SetupStatus::GazeMissing;
    }
    let failures: Vec<String> = results
        .iter()
        .filter_map(|(agent, result)| {
            result
                .as_ref()
                .err()
                .map(|err| format!("{}: {err}", agent.as_arg()))
        })
        .collect();
    if failures.is_empty() {
        SetupStatus::Done
    } else {
        SetupStatus::Failed(failures.join("; "))
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
