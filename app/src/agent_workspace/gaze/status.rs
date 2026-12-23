use futures::future::BoxFuture;
use warpui::AppContext;

use super::types::{GazeStatus, is_usage_error};
use super::{GazeClient, GazeError};

pub const LAUNCHCTL_PATH: &str = "/bin/launchctl";

pub fn status_args() -> Vec<String> {
    vec!["status".to_owned()]
}

pub fn is_status_unsupported(error: &GazeError) -> bool {
    match error {
        GazeError::Api { code, .. } => is_usage_error(code),
        GazeError::Exit { code, .. } => *code == 2,
        GazeError::Missing
        | GazeError::Timeout
        | GazeError::Spawn(_)
        | GazeError::Parse(_)
        | GazeError::Incompatible(_) => false,
    }
}

pub fn gaze_status(
    client: &GazeClient,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<GazeStatus, GazeError>> {
    client.run(status_args(), ctx)
}

pub fn daemon_label(configured: &str) -> Option<&str> {
    let label = configured.trim();
    (!label.is_empty()).then_some(label)
}

pub fn restart_daemon_args(uid: u32, label: &str) -> Vec<String> {
    vec![
        "kickstart".to_owned(),
        "-k".to_owned(),
        format!("gui/{uid}/{label}"),
    ]
}

#[cfg(target_os = "macos")]
pub fn restart_daemon(label: String) -> BoxFuture<'static, Result<(), String>> {
    use std::process::Stdio;

    use command::r#async::Command;
    use futures::FutureExt as _;

    let uid = nix::unistd::getuid().as_raw();
    async move {
        let status = Command::new(LAUNCHCTL_PATH)
            .args(restart_daemon_args(uid, &label))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status()
            .await
            .map_err(|err| format!("Could not run launchctl: {err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "launchctl could not restart the gaze daemon (exit code {})",
                status.code().unwrap_or(-1)
            ))
        }
    }
    .boxed()
}

#[cfg(not(target_os = "macos"))]
pub fn restart_daemon(_label: String) -> BoxFuture<'static, Result<(), String>> {
    Box::pin(futures::future::ready(Err(
        "Restarting the gaze daemon is only supported on macOS".to_owned(),
    )))
}

pub fn status_lines(status: &GazeStatus) -> Vec<String> {
    let database = match status.schema_version {
        Some(version) => format!("Database: {} (schema v{version})", status.db_path),
        None => format!("Database: {} (not created yet)", status.db_path),
    };
    let daemon = match (status.daemon.running, status.daemon.pid) {
        (true, Some(pid)) => format!("Daemon: running (pid {pid})"),
        (true, None) => "Daemon: running".to_owned(),
        (false, _) => "Daemon: stopped".to_owned(),
    };
    let mut lines = vec![format!("Version: {}", status.version), database, daemon];
    let p2p = &status.p2p;
    if p2p.enabled {
        let port = p2p
            .port
            .map(|port| format!(" on port {port}"))
            .unwrap_or_default();
        let shared = if p2p.projects.is_empty() {
            "none".to_owned()
        } else {
            p2p.projects.join(", ")
        };
        lines.push(format!("P2P: enabled{port} · shared brains: {shared}"));
        for peer in &p2p.peers {
            let last = peer.last_sync.as_deref().unwrap_or("never");
            let state = if peer.ok { "ok" } else { "failing" };
            lines.push(format!("Peer {}: last sync {last} · {state}", peer.name));
        }
    } else {
        lines.push("P2P: disabled".to_owned());
    }
    lines
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
