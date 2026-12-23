use std::path::Path;
use std::{fs, io};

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

#[test]
fn temp_names_are_random_siblings() {
    let path = Path::new("/Users/demo/.warp-oss/state/session.json");
    let first = temp_path_for(path).unwrap();
    let second = temp_path_for(path).unwrap();
    assert_ne!(first, second);
    assert_eq!(first.parent(), path.parent());
    assert!(is_atomic_temp_file(
        &first.file_name().unwrap().to_string_lossy()
    ));
}

#[test]
fn open_new_refuses_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("taken");
    fs::write(&path, b"x").unwrap();
    assert_eq!(
        open_new(&path, PRIVATE_FILE_MODE).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
}

#[cfg(unix)]
#[test]
fn open_new_never_follows_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(open_new(&link, PRIVATE_FILE_MODE).is_err());
    assert!(!target.exists());
}

#[cfg(unix)]
#[test]
fn write_atomic_replaces_a_symlink_instead_of_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    fs::write(&target, b"original").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();

    write_atomic(&link, b"new", PRIVATE_FILE_MODE).unwrap();

    assert_eq!(fs::read_to_string(&target).unwrap(), "original");
    assert!(
        !fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&link).unwrap(), "new");
}

#[cfg(unix)]
#[test]
fn private_mode_is_applied_regardless_of_umask() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secret.json");
    write_atomic(&path, b"{}", 0o640).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn paths_inside_an_account_pass() {
    let dir = tempfile::tempdir().unwrap();
    let account = dir.path().join("acme");
    fs::create_dir_all(account.join("claude")).unwrap();
    ensure_within_account(&account, &account.join("claude").join("CLAUDE.md")).unwrap();
    ensure_within_account(
        &account,
        &account.join("codex").join("agents").join("x.toml"),
    )
    .unwrap();
    assert!(ensure_within_account(&account, &dir.path().join("other").join("CLAUDE.md")).is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_inside_an_account_are_refused() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("CLAUDE.md"), "x").unwrap();

    let linked_cli = dir.path().join("linked-cli");
    fs::create_dir_all(&linked_cli).unwrap();
    symlink(&outside, linked_cli.join("claude")).unwrap();
    let error =
        ensure_within_account(&linked_cli, &linked_cli.join("claude/CLAUDE.md")).unwrap_err();
    assert!(error.to_string().contains("claude is a symbolic link"));

    let linked_file = dir.path().join("linked-file");
    fs::create_dir_all(linked_file.join("claude")).unwrap();
    symlink(
        outside.join("CLAUDE.md"),
        linked_file.join("claude/CLAUDE.md"),
    )
    .unwrap();
    assert!(ensure_within_account(&linked_file, &linked_file.join("claude/CLAUDE.md")).is_err());

    let linked_agents = dir.path().join("linked-agents");
    fs::create_dir_all(linked_agents.join("codex")).unwrap();
    symlink(&outside, linked_agents.join("codex/agents")).unwrap();
    assert!(
        ensure_within_account(&linked_agents, &linked_agents.join("codex/agents/x.toml")).is_err()
    );

    let inner_link = dir.path().join("inner-link");
    fs::create_dir_all(inner_link.join("real")).unwrap();
    symlink(inner_link.join("real"), inner_link.join("claude")).unwrap();
    assert!(ensure_within_account(&inner_link, &inner_link.join("claude/CLAUDE.md")).is_err());
}
