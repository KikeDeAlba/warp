use super::*;
use crate::agent_workspace::gaze::types::{DaemonStatus, P2pPeer, P2pStatus};

#[test]
fn restart_targets_the_user_launchd_service() {
    assert_eq!(
        restart_daemon_args(1234, "com.example.gaze"),
        vec!["kickstart", "-k", "gui/1234/com.example.gaze"]
    );
}

#[test]
fn old_gaze_without_status_is_detected() {
    assert!(is_status_unsupported(&GazeError::Api {
        code: "usage".to_owned(),
        message: "unrecognized subcommand 'status'".to_owned(),
    }));
    assert!(is_status_unsupported(&GazeError::Exit {
        code: 2,
        stderr_tail: String::new(),
    }));
    assert!(!is_status_unsupported(&GazeError::Api {
        code: "INTERNAL_ERROR".to_owned(),
        message: "boom".to_owned(),
    }));
    assert!(!is_status_unsupported(&GazeError::Missing));
}

#[test]
fn status_lines_describe_daemon_and_peers() {
    let status = GazeStatus {
        version: "0.10.0".to_owned(),
        db_path: "/Users/demo/.gaze/gaze.db".to_owned(),
        schema_version: Some(7),
        daemon: DaemonStatus {
            running: true,
            pid: Some(4242),
            socket: None,
        },
        p2p: P2pStatus {
            enabled: true,
            port: Some(7420),
            projects: vec!["acme".to_owned()],
            peers: vec![P2pPeer {
                name: "globex-laptop".to_owned(),
                last_sync: None,
                ok: false,
            }],
        },
    };
    assert_eq!(
        status_lines(&status),
        vec![
            "Version: 0.10.0",
            "Database: /Users/demo/.gaze/gaze.db (schema v7)",
            "Daemon: running (pid 4242)",
            "P2P: enabled on port 7420 · shared brains: acme",
            "Peer globex-laptop: last sync never · failing",
        ]
    );
    let stopped = status_lines(&GazeStatus::default());
    assert_eq!(
        stopped[1..],
        [
            "Database:  (not created yet)".to_owned(),
            "Daemon: stopped".to_owned(),
            "P2P: disabled".to_owned()
        ]
    );
}

#[cfg(unix)]
#[test]
fn old_gaze_status_failure_maps_to_unsupported() {
    use std::os::unix::fs::PermissionsExt as _;

    use super::super::runner::{DEFAULT_TIMEOUT, RunRequest, run_json};

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("gaze");
    std::fs::write(
        &program,
        r#"#!/bin/sh
printf '{"schemaVersion":1,"ok":false,"command":"status","error":{"code":"usage","message":"unrecognized subcommand"}}'
exit 2
"#,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let result: Result<GazeStatus, _> = warpui::r#async::block_on(run_json(RunRequest {
        program,
        args: status_args(),
        path_env: None,
        timeout: DEFAULT_TIMEOUT,
        stdin: None,
    }));
    assert!(is_status_unsupported(&result.unwrap_err()));
}

#[test]
fn blank_daemon_label_disables_the_restart() {
    assert_eq!(daemon_label(""), None);
    assert_eq!(daemon_label("   "), None);
    assert_eq!(daemon_label(" com.example.gaze "), Some("com.example.gaze"));
}
