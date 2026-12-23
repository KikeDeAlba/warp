use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use command::r#async::Command;
use futures::future::{self, Either};
use futures::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use serde::de::DeserializeOwned;
use warpui::r#async::Timer;

use super::GazeError;
use super::types::parse_envelope_parts;
use crate::util::path::{resolve_executable, resolve_executable_in_path};

pub const GAZE_EXECUTABLE: &str = "gaze";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;
pub const STDERR_TAIL_BYTES: usize = 4 * 1024;

/// One invocation of the gaze CLI. `--json` is appended to `args`.
#[derive(Clone, Debug)]
pub struct RunRequest {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// `PATH` for the child, normally the user's interactive shell PATH.
    pub path_env: Option<String>,
    pub timeout: Duration,
    pub stdin: Option<String>,
}

/// Resolves the gaze executable: the configured path when set, otherwise `gaze` in `path_env`
/// (falling back to the process `PATH`).
pub fn resolve_program(configured: &str, path_env: Option<&str>) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        return Some(PathBuf::from(configured));
    }
    let resolved = match path_env {
        Some(path) => resolve_executable_in_path(GAZE_EXECUTABLE, OsStr::new(path)),
        None => resolve_executable(GAZE_EXECUTABLE),
    };
    resolved.map(|path| path.into_owned())
}

/// Runs gaze and parses its JSON envelope. The child is killed when the timeout fires.
pub async fn run_json<T: DeserializeOwned>(request: RunRequest) -> Result<T, GazeError> {
    run_json_parts(request).await.map(|(data, _)| data)
}

pub async fn run_json_parts<T: DeserializeOwned>(
    request: RunRequest,
) -> Result<(T, Option<serde_json::Value>), GazeError> {
    let timeout = request.timeout;
    let run = run_to_completion(request);
    let timer = Timer::after(timeout);
    futures::pin_mut!(run);
    futures::pin_mut!(timer);
    let output = match future::select(run, timer).await {
        Either::Left((output, _)) => output?,
        Either::Right(_) => return Err(GazeError::Timeout),
    };
    match parse_envelope_parts(&output.stdout) {
        Ok(data) => Ok(data),
        Err(GazeError::Parse(_)) if output.exit_code != Some(0) => Err(GazeError::Exit {
            code: output.exit_code.unwrap_or(-1),
            stderr_tail: output.stderr_tail,
        }),
        Err(err) => Err(err),
    }
}

struct RunOutput {
    stdout: Vec<u8>,
    stderr_tail: String,
    exit_code: Option<i32>,
}

async fn run_to_completion(request: RunRequest) -> Result<RunOutput, GazeError> {
    let mut command = Command::new(&request.program);
    command
        .args(&request.args)
        .arg("--json")
        .stdin(if request.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(path_env) = &request.path_env {
        command.env("PATH", path_env);
    }
    let mut child = command
        .spawn()
        .map_err(|err| spawn_error(&request.program, err))?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (stdin_result, stdout, stderr, status) = futures::join!(
        write_all_and_close(stdin, request.stdin.as_deref().unwrap_or_default()),
        read_capped(stdout, MAX_STDOUT_BYTES + 1),
        read_capped(stderr, usize::MAX),
        child.status()
    );
    let stdout = stdout.map_err(|err| GazeError::Spawn(err.to_string()))?;
    if stdout.len() > MAX_STDOUT_BYTES {
        return Err(GazeError::Parse(
            "gaze output exceeds the size limit".to_owned(),
        ));
    }
    if let Err(err) = stdin_result {
        log::debug!("Failed to write gaze stdin: {err}");
    }
    let stderr = stderr.unwrap_or_default();
    let status = status.map_err(|err| GazeError::Spawn(err.to_string()))?;
    let stderr_tail = stderr_tail(&stderr);
    if !stderr_tail.is_empty() {
        log::debug!("gaze stderr: {stderr_tail}");
    }
    Ok(RunOutput {
        stdout,
        stderr_tail,
        exit_code: status.code(),
    })
}

fn spawn_error(program: &Path, err: io::Error) -> GazeError {
    if err.kind() == io::ErrorKind::NotFound {
        GazeError::Missing
    } else {
        log::debug!("Failed to spawn gaze at {}: {err}", program.display());
        GazeError::Spawn(err.to_string())
    }
}

async fn write_all_and_close<W: AsyncWrite + Unpin>(
    writer: Option<W>,
    input: &str,
) -> io::Result<()> {
    if let Some(mut writer) = writer {
        writer.write_all(input.as_bytes()).await?;
        writer.close().await?;
    }
    Ok(())
}

async fn read_capped<R: AsyncRead + Unpin>(reader: Option<R>, limit: usize) -> io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    if let Some(reader) = reader {
        reader.take(limit as u64).read_to_end(&mut buffer).await?;
    }
    Ok(buffer)
}

fn stderr_tail(stderr: &[u8]) -> String {
    let start = stderr.len().saturating_sub(STDERR_TAIL_BYTES);
    String::from_utf8_lossy(&stderr[start..]).trim().to_owned()
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
