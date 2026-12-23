use super::*;

#[test]
fn tilde_expands_to_home_only_at_the_start() {
    let home = Path::new("/Users/demo");
    assert_eq!(expand_tilde("~", Some(home)), PathBuf::from("/Users/demo"));
    assert_eq!(
        expand_tilde("~/projects/acme", Some(home)),
        PathBuf::from("/Users/demo/projects/acme")
    );
    assert_eq!(
        expand_tilde("/srv/~globex", Some(home)),
        PathBuf::from("/srv/~globex")
    );
    assert_eq!(expand_tilde("~/initech", None), PathBuf::from("~/initech"));
}

#[test]
fn resolve_accepts_existing_directories_and_rejects_the_rest() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("acme")).unwrap();
    std::fs::write(home.path().join("notes.txt"), "demo").unwrap();

    assert_eq!(
        resolve_directory("  ~/acme ", Some(home.path()), None),
        Ok(home.path().join("acme"))
    );
    assert_eq!(
        resolve_directory("acme", Some(home.path()), None),
        Ok(home.path().join("acme"))
    );
    assert_eq!(
        resolve_directory("~/notes.txt", Some(home.path()), None),
        Err(DirectoryError::NotADirectory)
    );
    assert_eq!(
        resolve_directory("~/globex", Some(home.path()), None),
        Err(DirectoryError::NotFound)
    );
    assert_eq!(
        resolve_directory("   ", Some(home.path()), None),
        Err(DirectoryError::Empty)
    );
}

#[test]
fn relative_paths_resolve_against_the_base_before_home() {
    let base = tempfile::tempdir().unwrap();
    std::fs::create_dir(base.path().join("contoso")).unwrap();
    assert_eq!(
        resolve_directory("contoso", Some(Path::new("/Users/demo")), Some(base.path())),
        Ok(base.path().join("contoso"))
    );
}

#[test]
fn display_shortens_home_to_tilde() {
    let home = Path::new("/Users/demo");
    assert_eq!(display_directory(Path::new("/Users/demo"), Some(home)), "~");
    assert_eq!(
        display_directory(Path::new("/Users/demo/acme"), Some(home)),
        "~/acme"
    );
    assert_eq!(
        display_directory(Path::new("/srv/globex"), Some(home)),
        "/srv/globex"
    );
}

#[test]
fn initial_directory_prefers_an_existing_active_cwd() {
    let active = tempfile::tempdir().unwrap();
    let home = PathBuf::from("/Users/demo");
    assert_eq!(
        initial_directory(Some(active.path().to_path_buf()), Some(home.clone())),
        Some(active.path().to_path_buf())
    );
    assert_eq!(
        initial_directory(Some(PathBuf::from("/nonexistent/acme")), Some(home.clone())),
        Some(home)
    );
    assert_eq!(initial_directory(None, None), None);
}

#[test]
fn completion_replaces_the_span_after_the_prefix() {
    let input = "~/pro";
    let line = completion_line(input);
    assert_eq!(line, "cd ~/pro");
    assert_eq!(
        apply_completion(input, 3, line.len(), "~/projects/"),
        "~/projects/"
    );
    assert_eq!(apply_completion("~/a b", 5, 8, "bc/"), "~/bc/");
    assert_eq!(apply_completion("acme", 0, 99, "globex/"), "globex/");
}

#[test]
fn suggestions_keep_directories_only() {
    let input = "~/p";
    let end = completion_line(input).len();
    let suggestions = directory_suggestions(
        input,
        3,
        end,
        [
            ("projects/", "~/projects/", true),
            ("plan.md", "~/plan.md", false),
            ("./", "~/./", true),
            ("public/", "~/public/", true),
        ],
    );
    assert_eq!(
        suggestions,
        vec![
            DirectorySuggestion {
                display: "projects/".to_owned(),
                value: "~/projects/".to_owned(),
            },
            DirectorySuggestion {
                display: "public/".to_owned(),
                value: "~/public/".to_owned(),
            },
        ]
    );
}
