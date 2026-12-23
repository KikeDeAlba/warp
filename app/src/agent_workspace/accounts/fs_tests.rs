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
fn import_detects_folder_kind_from_real_markers() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude-acme");
    fs::create_dir_all(claude.join("projects")).unwrap();
    fs::write(claude.join("settings.json"), "{}").unwrap();
    let credentials = dir.path().join("claude-creds");
    fs::create_dir_all(&credentials).unwrap();
    fs::write(credentials.join(".credentials.json"), "{}").unwrap();
    let codex = dir.path().join("codex-acme");
    fs::create_dir_all(&codex).unwrap();
    fs::write(codex.join("auth.json"), "{}").unwrap();
    let full = dir.path().join("globex");
    fs::create_dir_all(full.join("claude")).unwrap();
    fs::write(full.join("claude/.claude.json"), "{}").unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir_all(&empty).unwrap();

    assert_eq!(
        detect_import_kind(&claude),
        Some(ImportKind::Agent(SetupAgent::Claude))
    );
    assert_eq!(
        detect_import_kind(&credentials),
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
fn weak_markers_are_not_enough() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [&[&str]; 5] = [
        &["settings.json"],
        &["CLAUDE.md"],
        &["config.toml"],
        &["AGENTS.md"],
        &["projects/"],
    ];
    for (index, files) in cases.iter().enumerate() {
        let folder = dir.path().join(format!("case-{index}"));
        fs::create_dir_all(&folder).unwrap();
        for file in *files {
            if let Some(dir_name) = file.strip_suffix('/') {
                fs::create_dir_all(folder.join(dir_name)).unwrap();
            } else {
                fs::write(folder.join(file), "").unwrap();
            }
        }
        assert_eq!(detect_import_kind(&folder), None, "{files:?}");
    }
    let empty_account = dir.path().join("empty-account");
    fs::create_dir_all(empty_account.join("claude")).unwrap();
    fs::create_dir_all(empty_account.join("codex")).unwrap();
    assert_eq!(detect_import_kind(&empty_account), None);
}

#[test]
fn import_claude_folder_becomes_account_claude_dir() {
    let (dir, paths) = workspace();
    let source = dir.path().join("claude-acme");
    fs::create_dir_all(source.join("projects")).unwrap();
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
    fs::write(source.join("codex/auth.json"), "{}").unwrap();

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

fn claude_folder(parent: &Path, name: &str) -> PathBuf {
    let folder = parent.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(".credentials.json"), "{}").unwrap();
    folder
}

#[cfg(unix)]
#[test]
fn import_rejects_a_symlinked_folder() {
    let (dir, paths) = workspace();
    let real = claude_folder(dir.path(), "claude-real");
    let link = dir.path().join("claude-link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(matches!(
        import_account(&paths, &link, &account("acme")),
        Err(AccountFsError::Symlink)
    ));
    assert!(real.join(".credentials.json").exists());
}

#[cfg(unix)]
#[test]
fn symlinked_markers_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().join("elsewhere.json");
    fs::write(&elsewhere, "{}").unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.join("auth.json")).unwrap();
    assert_eq!(detect_import_kind(&folder), None);
}

#[test]
fn import_rejects_git_repositories() {
    let (dir, paths) = workspace();
    let source = claude_folder(dir.path(), "dotfiles");
    fs::create_dir_all(source.join(".git")).unwrap();
    assert!(matches!(
        import_account(&paths, &source, &account("acme")),
        Err(AccountFsError::GitRepository)
    ));
    assert!(source.exists());
}

#[test]
fn import_rejects_the_home_folder_and_its_parents() {
    let (dir, paths) = workspace();
    let home = claude_folder(dir.path(), "home-demo");
    for source in [home.clone(), dir.path().to_path_buf()] {
        assert!(matches!(
            import_account_with_home(&paths, &source, &account("acme"), Some(&home)),
            Err(AccountFsError::HomeDirectory)
        ));
    }
    assert!(home.join(".credentials.json").exists());
}

#[test]
fn canonical_accounts_handles_a_missing_accounts_dir() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("a").join("b");
    let canonical = canonicalize_existing_prefix(&missing).unwrap();
    assert_eq!(
        canonical,
        dir.path().canonicalize().unwrap().join("a").join("b")
    );
}

#[cfg(unix)]
#[test]
fn import_through_a_symlinked_warp_root_is_detected_as_nested() {
    let dir = tempfile::tempdir().unwrap();
    let real_root = dir.path().join("real-warp");
    fs::create_dir_all(real_root.join("accounts")).unwrap();
    let link_root = dir.path().join("warp-link");
    std::os::unix::fs::symlink(&real_root, &link_root).unwrap();
    let paths = WorkspacePaths::new(&link_root);
    let nested = claude_folder(&real_root.join("accounts"), "acme");
    assert!(matches!(
        import_account(&paths, &nested, &account("globex")),
        Err(AccountFsError::InsideAccounts)
    ));
}

#[test]
fn copy_verify_remove_moves_a_tree() {
    let dir = tempfile::tempdir().unwrap();
    let source = claude_folder(dir.path(), "source");
    fs::create_dir_all(source.join("projects/acme")).unwrap();
    fs::write(source.join("projects/acme/log.jsonl"), "line\n").unwrap();
    let target = dir.path().join("target");

    copy_verify_remove(&source, &target).unwrap();

    assert!(!source.exists());
    assert_eq!(
        fs::read_to_string(target.join("projects/acme/log.jsonl")).unwrap(),
        "line\n"
    );
    assert!(target.join(".credentials.json").is_file());
}

#[test]
fn copy_verify_remove_keeps_the_source_when_the_target_exists() {
    let dir = tempfile::tempdir().unwrap();
    let source = claude_folder(dir.path(), "source");
    let target = dir.path().join("target");
    fs::create_dir_all(&target).unwrap();
    assert!(copy_verify_remove(&source, &target).is_err());
    assert!(source.join(".credentials.json").exists());
}

#[cfg(unix)]
#[test]
fn global_links_into_finds_symlinks_to_the_account() {
    use std::os::unix::fs::symlink;

    let (dir, paths) = workspace();
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let acme = create_account(&paths, &account("acme")).unwrap();
    let globex = create_account(&paths, &account("globex")).unwrap();
    symlink(acme.join("claude"), home.join(".claude")).unwrap();
    symlink(globex.join("codex"), home.join(".codex")).unwrap();

    assert_eq!(global_links_into(&acme, &home), vec![".claude"]);
    assert_eq!(global_links_into(&globex, &home), vec![".codex"]);
}

#[cfg(unix)]
#[test]
fn global_links_into_follows_relative_and_dangling_links() {
    use std::os::unix::fs::symlink;

    let (dir, paths) = workspace();
    let home = dir.path().to_path_buf();
    let acme = create_account(&paths, &account("acme")).unwrap();
    symlink(".warp-oss/accounts/acme/claude", home.join(".claude")).unwrap();
    symlink(acme.join("codex-missing"), home.join(".codex")).unwrap();

    assert_eq!(global_links_into(&acme, &home), vec![".claude", ".codex"]);
}

#[test]
fn global_links_into_ignores_real_dirs_and_missing_entries() {
    let (dir, paths) = workspace();
    let home = dir.path().join("home");
    fs::create_dir_all(home.join(".claude")).unwrap();
    let acme = create_account(&paths, &account("acme")).unwrap();

    assert!(global_links_into(&acme, &home).is_empty());
}
