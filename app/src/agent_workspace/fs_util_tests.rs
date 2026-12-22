use std::fs;

use super::*;

#[test]
fn write_atomic_replaces_and_leaves_no_tmp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.json");
    fs::write(&path, b"old").unwrap();

    write_atomic(&path, b"{\"version\":1}", PRIVATE_FILE_MODE).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "{\"version\":1}");
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session.json".to_owned()]);
}

#[test]
fn write_atomic_fails_without_parent_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("session.json");
    assert!(write_atomic(&path, b"[]", PRIVATE_FILE_MODE).is_err());
    assert!(!path.exists());
}

#[test]
fn temp_files_are_recognized() {
    assert!(is_atomic_temp_file("abc.json.tmp-123"));
    assert!(!is_atomic_temp_file("abc.json"));
}

#[cfg(unix)]
#[test]
fn write_atomic_sets_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.json");
    write_atomic(&path, b"[]", PRIVATE_FILE_MODE).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_FILE_MODE);
}

#[cfg(unix)]
#[test]
fn ensure_private_dir_tightens_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("accounts").join("acme");
    fs::create_dir_all(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

    ensure_private_dir(&path).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_DIR_MODE);
}
