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
