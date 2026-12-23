use instant::Instant;

use super::*;
use crate::agent_workspace::gaze::types::Brain;

#[cfg(unix)]
fn fake_gaze(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let path = dir.join("gaze");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn request(program: PathBuf, timeout: Duration) -> RunRequest {
    RunRequest {
        program,
        args: vec!["brain".to_owned(), "ls".to_owned()],
        path_env: None,
        timeout,
        stdin: None,
    }
}

#[test]
fn configured_path_wins_over_lookup() {
    assert_eq!(
        resolve_program(" /Users/demo/bin/gaze ", Some("/nonexistent")),
        Some(PathBuf::from("/Users/demo/bin/gaze"))
    );
    assert_eq!(resolve_program("", Some("/nonexistent-dir-for-test")), None);
}

#[cfg(unix)]
#[test]
fn resolves_gaze_in_given_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = fake_gaze(dir.path(), "exit 0");
    let path_env = dir.path().to_string_lossy().into_owned();
    assert_eq!(resolve_program("", Some(&path_env)), Some(path));
}

#[test]
fn missing_binary_reports_missing() {
    let result: Result<Vec<Brain>, _> = warpui::r#async::block_on(run_json(request(
        PathBuf::from("/nonexistent-dir-for-test/gaze"),
        DEFAULT_TIMEOUT,
    )));
    assert_eq!(result, Err(GazeError::Missing));
}

#[cfg(unix)]
#[test]
fn successful_run_appends_json_flag_and_parses() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_gaze(
        dir.path(),
        r#"[ "$1 $2 $3" = "brain ls --json" ] || exit 9
printf '{"ok":true,"command":"brain ls","schemaVersion":1,"data":[{"name":"acme"}]}'"#,
    );
    let brains: Vec<Brain> =
        warpui::r#async::block_on(run_json(request(program, DEFAULT_TIMEOUT))).unwrap();
    assert_eq!(brains.len(), 1);
    assert_eq!(brains[0].name, "acme");
}

#[cfg(unix)]
#[test]
fn handled_error_exit_one_maps_to_api_error() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_gaze(
        dir.path(),
        r#"printf '{"ok":false,"command":"brain ls","schemaVersion":1,"error":{"code":"io","message":"disk full"}}'
exit 1"#,
    );
    let result: Result<Vec<Brain>, _> =
        warpui::r#async::block_on(run_json(request(program, DEFAULT_TIMEOUT)));
    assert_eq!(
        result,
        Err(GazeError::Api {
            code: "io".to_owned(),
            message: "disk full".to_owned(),
        })
    );
}

#[cfg(unix)]
#[test]
fn non_json_failure_reports_exit_with_stderr_tail() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_gaze(dir.path(), "echo 'usage: gaze' >&2\nexit 2");
    let result: Result<Vec<Brain>, _> =
        warpui::r#async::block_on(run_json(request(program, DEFAULT_TIMEOUT)));
    assert_eq!(
        result,
        Err(GazeError::Exit {
            code: 2,
            stderr_tail: "usage: gaze".to_owned(),
        })
    );
}

#[cfg(unix)]
#[test]
fn timeout_kills_process() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("finished");
    let program = fake_gaze(
        dir.path(),
        &format!("sleep 2\ntouch '{}'", marker.display()),
    );
    let started = Instant::now();
    let result: Result<Vec<Brain>, _> =
        warpui::r#async::block_on(run_json(request(program, Duration::from_millis(200))));
    assert_eq!(result, Err(GazeError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(2));
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!marker.exists(), "timed-out gaze process kept running");
}

#[test]
fn stderr_tail_keeps_last_bytes() {
    let long = "x".repeat(STDERR_TAIL_BYTES + 10) + "end";
    let tail = stderr_tail(long.as_bytes());
    assert_eq!(tail.len(), STDERR_TAIL_BYTES);
    assert!(tail.ends_with("end"));
}

#[cfg(unix)]
#[test]
fn stdin_reaches_gaze_and_meta_is_returned() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_gaze(
        dir.path(),
        r#"name=$(cat)
printf '{"ok":true,"command":"brain ls","schemaVersion":1,"meta":{"total":7},"data":[{"name":"%s"}]}' "$name""#,
    );
    let mut run = request(program, DEFAULT_TIMEOUT);
    run.stdin = Some("globex".to_owned());
    let (brains, meta): (Vec<Brain>, _) = warpui::r#async::block_on(run_json_parts(run)).unwrap();
    assert_eq!(brains[0].name, "globex");
    assert_eq!(meta.unwrap()["total"], 7);
}

#[cfg(unix)]
#[test]
fn stdin_stays_closed_without_input() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_gaze(
        dir.path(),
        r#"name=$(cat)
printf '{"ok":true,"command":"brain ls","schemaVersion":1,"data":[{"name":"x%s"}]}' "$name""#,
    );
    let brains: Vec<Brain> =
        warpui::r#async::block_on(run_json(request(program, DEFAULT_TIMEOUT))).unwrap();
    assert_eq!(brains[0].name, "x");
}
