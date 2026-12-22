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

::: agent !claude
Follow the general rules.
:::
";

#[test]
fn claude_frontmatter_shape() {
    let reviewer = subagent_for_claude(REVIEWER, "reviewer");
    assert_eq!(
        reviewer,
        "---\nname: reviewer\ndescription: Reviews the diff; use proactively before merging.\ntools: Read, Grep, Glob\nmodel: sonnet\neffort: high\nmaxTurns: 20\n---\n\nReview the diff.\n\n"
    );
}

#[test]
fn claude_drops_unknown_fields_and_keeps_body() {
    let source = "---\nname: demo\ndescription: d\npermissionMode: bypass\n---\nBody\n";
    assert_eq!(
        subagent_for_claude(source, "demo"),
        "---\nname: demo\ndescription: d\n---\nBody\n"
    );
}

#[test]
fn yaml_scalars_are_quoted_safely() {
    assert_eq!(yaml_scalar("plain"), "plain");
    assert_eq!(
        yaml_scalar("Reviews SQL: locks, indexes"),
        "'Reviews SQL: locks, indexes'"
    );
    assert_eq!(yaml_scalar("it's: fine"), "\"it's: fine\"");
    assert_eq!(
        yaml_scalar("it's \"mixed\": yes"),
        "\"it's \\\"mixed\\\": yes\""
    );
    assert_eq!(yaml_scalar(""), "''");
}

#[test]
fn claude_output_parses_back() {
    let source =
        "---\nname: colon\ndescription: Reviews SQL: locks, indexes\ntools: Read\n---\nBody\n";
    let output = subagent_for_claude(source, "colon");
    assert!(output.starts_with(
        "---\nname: colon\ndescription: 'Reviews SQL: locks, indexes'\ntools: Read\n---\nBody"
    ));
    let parsed = crate::agent_workspace::rules::render::parse_frontmatter(&output);
    assert_eq!(
        parsed.attributes.get("description").map(String::as_str),
        Some("Reviews SQL: locks, indexes")
    );
}
