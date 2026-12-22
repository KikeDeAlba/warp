use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use warpui::AppContext;

use super::DetectionState;
use crate::agent_workspace::ids::BuiltinAgent;
use crate::agent_workspace::settings::CustomAgent;
use crate::util::path::{resolve_executable, resolve_executable_in_path};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetectionResult {
    pub builtins: HashMap<BuiltinAgent, DetectionState>,
    pub custom: HashMap<String, Option<PathBuf>>,
}

pub fn resolve(executable: &str, path_env: Option<&str>) -> Option<PathBuf> {
    let executable = executable.trim();
    if executable.is_empty() {
        return None;
    }
    let resolved = match path_env {
        Some(path) => resolve_executable_in_path(executable, OsStr::new(path)),
        None => resolve_executable(executable),
    };
    resolved.map(|path| path.into_owned())
}

pub fn detect_all(custom_agents: &[CustomAgent], path_env: Option<&str>) -> DetectionResult {
    let builtins = BuiltinAgent::all()
        .map(|agent| {
            let state = match resolve(agent.executable(), path_env) {
                Some(path) => DetectionState::Found(path),
                None => DetectionState::NotFound,
            };
            (agent, state)
        })
        .collect();
    let custom = custom_agents
        .iter()
        .map(|agent| {
            let found = agent
                .detect_executable()
                .and_then(|executable| resolve(executable, path_env));
            (agent.id.clone(), found)
        })
        .collect();
    DetectionResult { builtins, custom }
}

pub fn detect_in_user_shell(
    custom_agents: Vec<CustomAgent>,
    ctx: &mut AppContext,
) -> BoxFuture<'static, DetectionResult> {
    let path_future = interactive_path(ctx);
    async move {
        let path_env = path_future.await;
        detect_all(&custom_agents, path_env.as_deref())
    }
    .boxed()
}

#[cfg(feature = "local_tty")]
fn interactive_path(ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
    use warpui::SingletonEntity as _;

    use crate::terminal::local_shell::LocalShellState;

    if !ctx.has_singleton_model::<LocalShellState>() {
        return futures::future::ready(None).boxed();
    }
    LocalShellState::handle(ctx)
        .update(ctx, |shell_state, ctx| {
            shell_state.get_interactive_path_env_var(ctx)
        })
        .boxed()
}

#[cfg(not(feature = "local_tty"))]
fn interactive_path(_ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
    futures::future::ready(None).boxed()
}

#[cfg(test)]
#[path = "detect_tests.rs"]
mod tests;
