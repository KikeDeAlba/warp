use std::collections::HashSet;

use chrono::TimeZone as _;
use uuid::Uuid;

use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn session(n: u128) -> SessionId {
    SessionId(Uuid::from_u128(n))
}

#[test]
fn encode_writes_contract_shape() {
    let updated_at = Utc.with_ymd_and_hms(2026, 12, 22, 20, 0, 0).unwrap();

    let bytes = encode(&[brain("acme"), brain("globex")], updated_at);

    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "{\"version\":1,\"brains\":[\"acme\",\"globex\"],\"updated_at\":\"2026-12-22T20:00:00Z\"}\n"
    );
}

#[test]
fn parse_rejects_unknown_version() {
    let bytes = br#"{"version":2,"brains":["acme"],"updated_at":"2026-12-22T20:00:00Z"}"#;

    assert_eq!(parse(bytes), None);
}

#[test]
fn parse_drops_invalid_and_duplicate_names() {
    let bytes =
        br#"{"version":1,"brains":["acme","../etc","acme","globex"],"updated_at":"2026-12-22T20:00:00Z"}"#;

    assert_eq!(parse(bytes), Some(vec![brain("acme"), brain("globex")]));
}

#[test]
fn read_reports_missing_and_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    let invalid = dir.path().join("invalid.json");
    std::fs::write(&invalid, "not json").unwrap();

    assert_eq!(
        read(&dir.path().join("absent.json")),
        SessionFileRead::Missing
    );
    assert_eq!(read(&invalid), SessionFileRead::Invalid);
}

#[test]
fn writer_applies_requests_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let sessions_dir = dir.path().join("brain_sessions");
    let writer = SessionFileWriter::spawn(sessions_dir.clone()).unwrap();

    writer.write(session(1), vec![brain("acme")]);
    writer.write(session(1), vec![brain("acme"), brain("globex")]);
    writer.write(session(2), vec![brain("globex")]);
    writer.delete(session(2));
    writer.write(session(1), vec![brain("globex")]);
    writer.flush();

    assert_eq!(
        read(&session_file_path(&sessions_dir, session(1))),
        SessionFileRead::Valid(vec![brain("globex")])
    );
    assert_eq!(
        read(&session_file_path(&sessions_dir, session(2))),
        SessionFileRead::Missing
    );
}

#[cfg(unix)]
#[test]
fn writer_creates_private_dir_and_files() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let sessions_dir = dir.path().join("brain_sessions");
    let writer = SessionFileWriter::spawn(sessions_dir.clone()).unwrap();

    writer.write(session(1), Vec::new());
    writer.flush();

    let dir_mode = std::fs::metadata(&sessions_dir)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let file_mode = std::fs::metadata(session_file_path(&sessions_dir, session(1)))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
    assert_eq!(file_mode, 0o600);
}

#[test]
fn gc_removes_unrestored_and_tmp_files() {
    let dir = tempfile::tempdir().unwrap();
    let kept = session_file_path(dir.path(), session(1));
    let stale = session_file_path(dir.path(), session(2));
    let tmp = dir.path().join(format!("{}.json.tmp-4242", session(3)));
    let unrelated = dir.path().join("notes.json");
    for path in [&kept, &stale, &tmp, &unrelated] {
        std::fs::write(path, "{}").unwrap();
    }

    let removed = collect_garbage(dir.path(), &HashSet::from([session(1)])).unwrap();

    assert_eq!(removed, 2);
    assert!(kept.exists());
    assert!(!stale.exists());
    assert!(!tmp.exists());
    assert!(unrelated.exists());
}
