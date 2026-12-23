use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;
use settings::Setting as _;
use warpui::{AppContext, Entity, SingletonEntity};

use super::settings::AgentWorkspaceSettings;

pub mod brain;
pub mod notes;
pub mod pending;
pub mod rules;
pub mod runner;
pub mod setup;
pub mod status;
pub mod types;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GazeAvailability {
    #[default]
    Unknown,
    Available {
        path: PathBuf,
    },
    Missing,
    Incompatible {
        schema_version: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GazeError {
    #[error("gaze is not installed")]
    Missing,
    #[error("gaze did not answer in time")]
    Timeout,
    #[error("could not run gaze: {0}")]
    Spawn(String),
    #[error("gaze exited with code {code}")]
    Exit { code: i32, stderr_tail: String },
    #[error("gaze error {code}: {message}")]
    Api { code: String, message: String },
    #[error("unexpected gaze output: {0}")]
    Parse(String),
    #[error("unsupported gaze schema version {0}")]
    Incompatible(u32),
}

#[derive(Default)]
struct GazeState {
    configured: String,
    resolved: Option<PathBuf>,
    availability: GazeAvailability,
}

/// Runs gaze commands. Cheap to clone; clones share the resolved binary and availability.
#[derive(Clone, Default)]
pub struct GazeClient {
    state: Arc<Mutex<GazeState>>,
}

impl GazeClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn availability(&self) -> GazeAvailability {
        self.lock().availability.clone()
    }

    /// Runs `gaze <args> --json` and returns its `data`. The returned future does non-blocking
    /// process I/O; hand it to `ctx.spawn`.
    pub fn run<T: DeserializeOwned + Send + 'static>(
        &self,
        args: Vec<String>,
        ctx: &mut AppContext,
    ) -> BoxFuture<'static, Result<T, GazeError>> {
        self.run_parts(args, None, ctx)
            .map(|result| result.map(|(data, _)| data))
            .boxed()
    }

    pub fn run_parts<T: DeserializeOwned + Send + 'static>(
        &self,
        args: Vec<String>,
        stdin: Option<String>,
        ctx: &mut AppContext,
    ) -> BoxFuture<'static, Result<(T, Option<serde_json::Value>), GazeError>> {
        let configured = if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            AgentWorkspaceSettings::as_ref(ctx)
                .gaze_path
                .value()
                .clone()
        } else {
            String::new()
        };
        let cached = {
            let mut state = self.lock();
            if state.configured != configured {
                state.configured = configured.clone();
                state.resolved = None;
            }
            state.resolved.clone()
        };
        let path_future = interactive_path(ctx);
        let client = self.clone();
        async move {
            let path_env = path_future.await;
            let Some(program) =
                cached.or_else(|| runner::resolve_program(&configured, path_env.as_deref()))
            else {
                client.record::<()>(&Err(GazeError::Missing), None);
                return Err(GazeError::Missing);
            };
            let result = runner::run_json_parts::<T>(runner::RunRequest {
                program: program.clone(),
                args,
                path_env,
                timeout: runner::DEFAULT_TIMEOUT,
                stdin,
            })
            .await;
            client.record(&result, Some(program));
            result
        }
        .boxed()
    }

    fn record<T>(&self, result: &Result<T, GazeError>, program: Option<PathBuf>) {
        let mut state = self.lock();
        match result {
            Ok(_) | Err(GazeError::Api { .. }) | Err(GazeError::Exit { .. }) => {
                if let Some(path) = program {
                    state.availability = GazeAvailability::Available { path: path.clone() };
                    state.resolved = Some(path);
                }
            }
            Err(GazeError::Missing) | Err(GazeError::Spawn(_)) => {
                state.resolved = None;
                state.availability = GazeAvailability::Missing;
            }
            Err(GazeError::Incompatible(schema_version)) => {
                state.availability = GazeAvailability::Incompatible {
                    schema_version: *schema_version,
                };
            }
            Err(GazeError::Timeout) | Err(GazeError::Parse(_)) => {}
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GazeState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Entity for GazeClient {
    type Event = ();
}

impl SingletonEntity for GazeClient {}

#[cfg(feature = "local_tty")]
pub(crate) fn interactive_path(ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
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
pub(crate) fn interactive_path(_ctx: &mut AppContext) -> BoxFuture<'static, Option<String>> {
    futures::future::ready(None).boxed()
}
