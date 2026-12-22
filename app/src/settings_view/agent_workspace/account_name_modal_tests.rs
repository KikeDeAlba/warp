use super::*;

fn rename_acme() -> AccountNameModalMode {
    AccountNameModalMode::Rename {
        from: AccountName::new("acme").unwrap(),
    }
}

#[test]
fn create_requires_a_valid_name() {
    let mode = AccountNameModalMode::Create;
    assert!(can_submit(&mode, "acme", ""));
    assert!(can_submit(&mode, " globex.dev ", ""));
    for name in ["", "Acme", "../acme", ".trash", "a b"] {
        assert!(!can_submit(&mode, name, ""), "{name}");
    }
}

#[test]
fn rename_requires_a_different_name() {
    assert!(!can_submit(&rename_acme(), "acme", ""));
    assert!(can_submit(&rename_acme(), "acme-old", ""));
}

#[test]
fn import_requires_a_path() {
    let mode = AccountNameModalMode::Import;
    assert!(!can_submit(&mode, "acme", "  "));
    assert!(can_submit(&mode, "acme", "/Users/demo/.claude-acme"));
}

#[test]
fn rename_and_import_warn_about_claude_login() {
    assert_eq!(AccountNameModalMode::Create.warning(), None);
    assert!(rename_acme().warning().unwrap().contains("/login"));
    assert!(
        AccountNameModalMode::Import
            .warning()
            .unwrap()
            .contains("/login")
    );
    assert_eq!(rename_acme().title(), "Rename account acme");
}

#[test]
fn expand_home_resolves_tilde() {
    let home = dirs::home_dir().unwrap();
    assert_eq!(expand_home("~/.claude-acme"), home.join(".claude-acme"));
    assert_eq!(expand_home("~"), home);
    assert_eq!(
        expand_home(" /Users/demo/.codex "),
        PathBuf::from("/Users/demo/.codex")
    );
}
