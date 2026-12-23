use super::*;

const REVIEWER: &str = "---
name: reviewer
description: Reviews the diff; use proactively before merging.
tools: Read, Grep, Glob
model: sonnet
effort: high
maxTurns: 20
---

Review the diff.
";

#[test]
fn parse_subagent_reads_every_field() {
    let agent = parse_subagent(REVIEWER, RenderAgent::Claude, "fallback");
    assert_eq!(agent.name, "reviewer");
    assert_eq!(
        agent.description,
        "Reviews the diff; use proactively before merging."
    );
    assert_eq!(
        agent.tools,
        Some(vec![
            "Read".to_owned(),
            "Grep".to_owned(),
            "Glob".to_owned()
        ])
    );
    assert_eq!(agent.model.as_deref(), Some("sonnet"));
    assert_eq!(agent.effort.as_deref(), Some("high"));
    assert_eq!(agent.max_turns, Some(20));
    assert_eq!(agent.body, "\nReview the diff.\n");
}

#[test]
fn parse_subagent_defaults() {
    let agent = parse_subagent(
        "---\ndescription: d\nmaxTurns: 0\n---\nbody",
        RenderAgent::Codex,
        "demo",
    );
    assert_eq!(agent.name, "demo");
    assert_eq!(agent.tools, None);
    assert_eq!(agent.max_turns, None);
    assert!(agent.allows(&["Bash"]));
}

#[test]
fn per_agent_blocks_change_the_parsed_fields() {
    let source = "---\nname: demo\ndescription: d\n::: agent codex\neffort: max\n:::\n---\nbody";
    assert_eq!(
        parse_subagent(source, RenderAgent::Codex, "demo")
            .effort
            .as_deref(),
        Some("max")
    );
    assert_eq!(
        parse_subagent(source, RenderAgent::Claude, "demo").effort,
        None
    );
}

#[test]
fn valid_source_has_no_errors() {
    assert!(validate_source("reviewer", REVIEWER).is_empty());
}

#[test]
fn missing_frontmatter_is_reported_alone() {
    assert_eq!(
        validate_source("demo", "no frontmatter"),
        vec!["missing frontmatter".to_owned()]
    );
}

#[test]
fn validation_checks_name_description_effort_turns_and_body() {
    let errors = validate_source(
        "Bad",
        "---\nname: Bad\neffort: extreme\nmaxTurns: 900\npermissionMode: bypass\n---\n\n",
    )
    .join(" | ");
    for expected in [
        "file name must use lowercase",
        "description is required",
        "effort must be one of",
        "maxTurns must be an integer from 1 to 500",
        "unknown frontmatter key \"permissionMode\"",
        "body is empty",
    ] {
        assert!(errors.contains(expected), "{expected} missing in {errors}");
    }
    let mismatch = validate_source("demo", "---\nname: other\ndescription: d\n---\nbody");
    assert_eq!(
        mismatch,
        vec!["name \"other\" must match the file name \"demo\"".to_owned()]
    );
}

#[test]
fn load_sources_reads_markdown_files_sorted() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("zeta.md"),
        REVIEWER.replace("reviewer", "zeta"),
    )
    .unwrap();
    fs::write(dir.path().join("alpha.md"), "no frontmatter").unwrap();
    fs::write(dir.path().join("notes.txt"), "ignored").unwrap();

    let sources = load_sources(dir.path()).unwrap();
    let names: Vec<_> = sources.iter().map(|source| source.name.as_str()).collect();
    assert_eq!(names, vec!["alpha", "zeta"]);
    assert!(!sources[0].is_valid());
    assert!(sources[1].is_valid());
}

#[test]
fn missing_folder_has_no_sources() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load_sources(&dir.path().join("agents")).unwrap().is_empty());
}

#[test]
fn new_subagent_gets_a_free_valid_name() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join("agents");
    let first = create_subagent_source(&agents).unwrap();
    let second = create_subagent_source(&agents).unwrap();
    assert_eq!(first, agents.join("new-subagent.md"));
    assert_eq!(second, agents.join("new-subagent-2.md"));
    let markdown = fs::read_to_string(&second).unwrap();
    assert!(validate_source("new-subagent-2", &markdown).is_empty());
}

fn full_form() -> SubagentForm {
    SubagentForm {
        name: "reviewer".to_owned(),
        description: "Reviews the diff: use proactively before merging.".to_owned(),
        tools: Some(vec!["Read".to_owned(), "mcp__acme__search".to_owned()]),
        model: Some("sonnet".to_owned()),
        effort: Some("high".to_owned()),
        max_turns: Some(20),
        body: "Review the diff.\n\n::: agent claude\nOnly Claude.\n:::\n".to_owned(),
    }
}

#[test]
fn form_round_trips_through_markdown() {
    let form = full_form();
    let markdown = form.to_markdown();
    assert_eq!(
        SubagentForm::from_markdown(&markdown, "reviewer").unwrap(),
        form
    );
    assert!(validate_source("reviewer", &markdown).is_empty());
    let parsed = parse_subagent(&markdown, RenderAgent::Claude, "reviewer");
    assert_eq!(parsed.description, form.description);
    assert_eq!(parsed.tools, form.tools);
    assert_eq!(parsed.max_turns, Some(20));
    assert!(parsed.body.contains("Only Claude."));
    assert!(
        !parse_subagent(&markdown, RenderAgent::Codex, "reviewer")
            .body
            .contains("Only Claude.")
    );
}

#[test]
fn form_reads_an_existing_source() {
    let form = SubagentForm::from_markdown(REVIEWER, "reviewer").unwrap();
    assert_eq!(form.name, "reviewer");
    assert_eq!(form.effort.as_deref(), Some("high"));
    assert_eq!(form.body, "Review the diff.\n");
    assert_eq!(
        SubagentForm::from_markdown(&form.to_markdown(), "x").unwrap(),
        form
    );
}

#[test]
fn form_keeps_quotes_and_flattens_newlines() {
    let form = SubagentForm {
        description: "\"Quoted\" start and end 'x'".to_owned(),
        ..full_form()
    };
    let parsed = SubagentForm::from_markdown(&form.to_markdown(), "reviewer").unwrap();
    assert_eq!(parsed.description, form.description);

    let multiline = SubagentForm {
        description: "line one\nline two".to_owned(),
        ..full_form()
    };
    let parsed = SubagentForm::from_markdown(&multiline.to_markdown(), "reviewer").unwrap();
    assert_eq!(parsed.description, "line one line two");
}

#[test]
fn form_without_optional_fields_omits_their_keys() {
    let form = SubagentForm {
        tools: None,
        model: None,
        effort: Some(String::new()),
        max_turns: None,
        ..full_form()
    };
    let markdown = form.to_markdown();
    for key in ["tools:", "model:", "effort:", "maxTurns:"] {
        assert!(!markdown.contains(key), "{key} in {markdown}");
    }
    let parsed = SubagentForm::from_markdown(&markdown, "reviewer").unwrap();
    assert_eq!(parsed.tools, None);
    assert_eq!(parsed.effort, None);
}

#[test]
fn form_refuses_sources_it_cannot_represent() {
    let per_agent = "---\nname: demo\ndescription: d\n::: agent codex\neffort: max\n:::\n---\nbody";
    assert!(
        SubagentForm::from_markdown(per_agent, "demo")
            .unwrap_err()
            .contains("per-agent")
    );
    let unknown = "---\nname: demo\ndescription: d\ncolor: red\n---\nbody";
    assert!(
        SubagentForm::from_markdown(unknown, "demo")
            .unwrap_err()
            .contains("color")
    );
    assert_eq!(
        SubagentForm::from_markdown("plain", "demo").unwrap_err(),
        "missing frontmatter"
    );
}

#[test]
fn form_validation_reports_sync_errors() {
    let form = SubagentForm {
        name: "Bad Name".to_owned(),
        effort: Some("extreme".to_owned()),
        ..full_form()
    };
    let errors = form.validate().join(" | ");
    assert!(errors.contains("file name must use lowercase"), "{errors}");
    assert!(errors.contains("effort must be one of"), "{errors}");
    assert_eq!(
        SubagentForm {
            name: " ".to_owned(),
            ..full_form()
        }
        .validate(),
        vec!["name is required".to_owned()]
    );
}

#[test]
fn template_form_is_valid_and_uses_a_free_name() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("new-subagent.md"), REVIEWER).unwrap();
    let form = SubagentForm::template(dir.path());
    assert_eq!(form.name, "new-subagent-2");
    assert!(form.validate().is_empty());
}

#[test]
fn save_form_creates_and_renames_files() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join("agents");
    let form = full_form();
    let path = save_subagent_form(&agents, None, &form).unwrap();
    assert_eq!(path, agents.join("reviewer.md"));
    assert_eq!(fs::read_to_string(&path).unwrap(), form.to_markdown());

    let renamed = SubagentForm {
        name: "auditor".to_owned(),
        ..form.clone()
    };
    let new_path = save_subagent_form(&agents, Some(&path), &renamed).unwrap();
    assert_eq!(new_path, agents.join("auditor.md"));
    assert!(!path.exists());
    let names: Vec<_> = load_sources(&agents)
        .unwrap()
        .into_iter()
        .map(|source| source.name)
        .collect();
    assert_eq!(names, vec!["auditor"]);
}

#[test]
fn save_form_refuses_taken_names_and_invalid_forms() {
    let dir = tempfile::tempdir().unwrap();
    let form = full_form();
    let first = save_subagent_form(dir.path(), None, &form).unwrap();
    let err = save_subagent_form(dir.path(), None, &form).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);

    let other = SubagentForm {
        name: "other".to_owned(),
        ..form.clone()
    };
    let other_path = save_subagent_form(dir.path(), None, &other).unwrap();
    let err = save_subagent_form(dir.path(), Some(&other_path), &form).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert!(other_path.exists() && first.exists());

    let invalid = SubagentForm {
        body: String::new(),
        ..form
    };
    let err = save_subagent_form(dir.path(), Some(&first), &invalid).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn duplicate_copies_with_a_free_name() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("reviewer.md");
    fs::write(&original, REVIEWER).unwrap();
    let copy = duplicate_subagent(dir.path(), &original).unwrap();
    assert_eq!(copy, dir.path().join("reviewer-copy.md"));
    let markdown = fs::read_to_string(&copy).unwrap();
    assert!(validate_source("reviewer-copy", &markdown).is_empty());
    assert!(markdown.contains("Review the diff."));

    let second = duplicate_subagent(dir.path(), &original).unwrap();
    assert_eq!(second, dir.path().join("reviewer-copy-2.md"));
}

#[test]
fn duplicate_adds_a_missing_name_and_keeps_long_names_valid() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("demo.md");
    fs::write(&original, "---\ndescription: d\n---\nbody").unwrap();
    let copy = duplicate_subagent(dir.path(), &original).unwrap();
    assert!(validate_source("demo-copy", &fs::read_to_string(copy).unwrap()).is_empty());

    let name = duplicate_name(dir.path(), &"a".repeat(64));
    assert!(is_valid_name(&name), "{name}");
    assert!(name.ends_with("-copy"));
}

#[test]
fn trash_moves_the_file_with_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reviewer.md");
    fs::write(&path, REVIEWER).unwrap();
    let now = chrono::TimeZone::with_ymd_and_hms(&Local, 2026, 1, 2, 3, 4, 5).unwrap();
    let trashed = trash_subagent(dir.path(), &path, now).unwrap();
    assert_eq!(
        trashed,
        dir.path()
            .join(".trash")
            .join("reviewer-20260102T030405.md")
    );
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(&trashed).unwrap(), REVIEWER);
    assert!(load_sources(dir.path()).unwrap().is_empty());

    fs::write(&path, REVIEWER).unwrap();
    let again = trash_subagent(dir.path(), &path, now).unwrap();
    assert_eq!(
        again,
        dir.path()
            .join(".trash")
            .join("reviewer-20260102T030405-2.md")
    );
}

#[test]
fn form_refuses_frontmatter_it_cannot_round_trip() {
    for markdown in [
        "---\nname: acme\ntools:\n  - Read\n  - Bash\n---\nBody\n",
        "---\nname: acme\ndescription: |\n  Long text\n---\nBody\n",
        "---\n# reviewer for Acme\nname: acme\n---\nBody\n",
    ] {
        let error = SubagentForm::from_markdown(markdown, "acme").unwrap_err();
        assert!(error.contains("edit the .md file"), "{error}");
    }
    assert!(
        SubagentForm::from_markdown(
            "---\nname: acme\n\ndescription: Reviews\n---\nBody\n",
            "acme"
        )
        .is_ok()
    );
}

#[test]
fn duplicate_derives_a_valid_name_from_any_file_name() {
    assert_eq!(valid_subagent_name("Acme Reviewer"), "acme-reviewer");
    assert_eq!(valid_subagent_name("_globex"), "globex");
    assert_eq!(valid_subagent_name("!!!"), "subagent");

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Acme Reviewer.md");
    std::fs::write(&source, "---\nname: Acme Reviewer\n---\nBody\n").unwrap();
    let copy = duplicate_subagent(dir.path(), &source).unwrap();
    assert_eq!(copy, dir.path().join("acme-reviewer-copy.md"));
    let text = std::fs::read_to_string(copy).unwrap();
    assert!(text.contains("name: acme-reviewer-copy"), "{text}");
}

#[cfg(unix)]
#[test]
fn rename_is_reverted_when_the_old_file_cannot_be_removed() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    let previous = locked.join("acme.md");
    std::fs::write(&previous, "---\nname: acme\n---\nBody\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    let mut form =
        SubagentForm::from_markdown("---\nname: acme\ndescription: Reviews\n---\nBody\n", "acme")
            .unwrap();
    form.name = "globex".to_owned();
    let result = save_subagent_form(dir.path(), Some(&previous), &form);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(result.is_err());
    assert!(!dir.path().join("globex.md").exists());
    assert!(previous.exists());
}
