use std::fs;

use super::*;

fn account(name: &str) -> AccountName {
    AccountName::new(name).unwrap()
}

fn workspace() -> (tempfile::TempDir, WorkspacePaths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = WorkspacePaths::new(dir.path().join(".warp-oss"));
    (dir, paths)
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn create_makes_private_claude_and_codex_dirs() {
    let (_dir, paths) = workspace();
    let created = create_account(&paths, &account("acme")).unwrap();

    assert_eq!(created, paths.account_dir(&account("acme")));
    assert!(created.join("claude").is_dir());
    assert!(created.join("codex").is_dir());
    #[cfg(unix)]
    for path in [
        created.clone(),
        created.join("claude"),
        created.join("codex"),
    ] {
        assert_eq!(mode(&path), 0o700, "{path:?}");
    }
}

#[test]
fn duplicate_name_is_rejected() {
    let (_dir, paths) = workspace();
    create_account(&paths, &account("acme")).unwrap();
    assert!(matches!(
        create_account(&paths, &account("acme")),
        Err(AccountFsError::AlreadyExists(_))
    ));
}

#[test]
fn reload_lists_only_valid_dirs() {
    let (_dir, paths) = workspace();
    create_account(&paths, &account("globex")).unwrap();
    create_account(&paths, &account("acme")).unwrap();
    fs::create_dir_all(paths.accounts_trash_dir()).unwrap();
    fs::create_dir_all(paths.accounts_dir().join("Not Valid")).unwrap();
    fs::write(paths.accounts_dir().join("notes.txt"), "demo").unwrap();
    fs::remove_dir(paths.account_dir(&account("globex")).join("codex")).unwrap();

    let accounts = list_accounts(&paths).unwrap();

    let names: Vec<&str> = accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, vec!["acme", "globex"]);
    assert!(accounts[1].has_claude);
    assert!(!accounts[1].has_codex);
}

#[test]
fn missing_accounts_dir_lists_nothing() {
    let (_dir, paths) = workspace();
    assert!(list_accounts(&paths).unwrap().is_empty());
}

#[test]
fn rename_moves_the_folder() {
    let (_dir, paths) = workspace();
    create_account(&paths, &account("acme")).unwrap();
    fs::write(
        paths
            .account_dir(&account("acme"))
            .join("claude/settings.json"),
        "{}",
    )
    .unwrap();

    rename_account(&paths, &account("acme"), &account("acme-old")).unwrap();

    assert!(!paths.account_dir(&account("acme")).exists());
    assert!(
        paths
            .account_dir(&account("acme-old"))
            .join("claude/settings.json")
            .is_file()
    );
}

#[test]
fn rename_refuses_existing_target() {
    let (_dir, paths) = workspace();
    create_account(&paths, &account("acme")).unwrap();
    create_account(&paths, &account("globex")).unwrap();
    assert!(matches!(
        rename_account(&paths, &account("acme"), &account("globex")),
        Err(AccountFsError::AlreadyExists(_))
    ));
}

#[test]
fn delete_moves_to_trash_with_timestamp() {
    let (_dir, paths) = workspace();
    create_account(&paths, &account("acme")).unwrap();

    let first = trash_account(&paths, &account("acme"), "20261222-200000").unwrap();
    create_account(&paths, &account("acme")).unwrap();
    let second = trash_account(&paths, &account("acme"), "20261222-200000").unwrap();

    assert_eq!(
        first,
        paths.accounts_trash_dir().join("acme-20261222-200000")
    );
    assert_eq!(
        second,
        paths.accounts_trash_dir().join("acme-20261222-200000-2")
    );
    assert!(first.join("claude").is_dir());
    assert!(!paths.account_dir(&account("acme")).exists());
    assert!(list_accounts(&paths).unwrap().is_empty());
}

#[test]
fn trash_of_unknown_account_fails() {
    let (_dir, paths) = workspace();
    assert!(matches!(
        trash_account(&paths, &account("acme"), "20261222-200000"),
        Err(AccountFsError::NotFound(_))
    ));
}

#[test]
fn import_detects_folder_kind() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-acme");
    fs::create_dir_all(claude.join("projects")).unwrap();
    let codex = dir.path().join("codex-acme");
    fs::create_dir_all(&codex).unwrap();
    fs::write(codex.join("config.toml"), "").unwrap();
    let full = dir.path().join("globex");
    fs::create_dir_all(full.join("claude")).unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir_all(&empty).unwrap();

    assert_eq!(
        detect_import_kind(&claude),
        Some(ImportKind::Agent(SetupAgent::Claude))
    );
    assert_eq!(
        detect_import_kind(&codex),
        Some(ImportKind::Agent(SetupAgent::Codex))
    );
    assert_eq!(detect_import_kind(&full), Some(ImportKind::Account));
    assert_eq!(detect_import_kind(&empty), None);
}

#[test]
fn import_claude_folder_becomes_account_claude_dir() {
    let (dir, paths) = workspace();
    let source = dir.path().join("claude-acme");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("settings.json"), "{}").unwrap();

    let kind = import_account(&paths, &source, &account("acme")).unwrap();

    assert_eq!(kind, ImportKind::Agent(SetupAgent::Claude));
    assert!(!source.exists());
    let account_dir = paths.account_dir(&account("acme"));
    assert!(account_dir.join("claude/settings.json").is_file());
    assert!(account_dir.join("codex").is_dir());
}

#[test]
fn import_into_existing_account_refuses_existing_agent_dir() {
    let (dir, paths) = workspace();
    create_account(&paths, &account("acme")).unwrap();
    let source = dir.path().join("codex-acme");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("auth.json"), "{}").unwrap();

    assert!(matches!(
        import_account(&paths, &source, &account("acme")),
        Err(AccountFsError::AgentDirExists(_, "codex"))
    ));
    assert!(source.exists());
}

#[test]
fn import_account_folder_moves_whole_folder() {
    let (dir, paths) = workspace();
    let source = dir.path().join("globex");
    fs::create_dir_all(source.join("codex")).unwrap();
    fs::write(source.join("codex/config.toml"), "").unwrap();

    let kind = import_account(&paths, &source, &account("globex")).unwrap();

    assert_eq!(kind, ImportKind::Account);
    let account_dir = paths.account_dir(&account("globex"));
    assert!(account_dir.join("codex/config.toml").is_file());
    assert!(account_dir.join("claude").is_dir());
}

#[test]
fn import_rejects_unrecognized_and_nested_folders() {
    let (dir, paths) = workspace();
    let empty = dir.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        import_account(&paths, &empty, &account("acme")),
        Err(AccountFsError::Unrecognized)
    ));

    create_account(&paths, &account("acme")).unwrap();
    let nested = paths.account_dir(&account("acme")).join("claude");
    assert!(matches!(
        import_account(&paths, &nested, &account("globex")),
        Err(AccountFsError::InsideAccounts)
    ));
    assert!(matches!(
        import_account(&paths, paths.root(), &account("globex")),
        Err(AccountFsError::InsideAccounts)
    ));
}
