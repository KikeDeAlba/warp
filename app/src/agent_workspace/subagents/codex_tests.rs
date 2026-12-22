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

const BUILDER: &str = "---
name: builder
description: Builds features end to end.
model: opus
effort: max
---

Build it.
";

#[test]
fn subagents_convert_to_codex_toml() {
    let reviewer = subagent_for_codex(REVIEWER, "reviewer");
    assert!(reviewer.starts_with(
        "name = \"reviewer\"\ndescription = \"Reviews the diff; use proactively before merging.\"\nmodel_reasoning_effort = \"high\"\ndeveloper_instructions = '''\n"
    ));
    assert!(reviewer.ends_with("[features]\nshell_tool = false\n"));
    assert!(reviewer.contains("Follow the general rules."));
    assert!(!reviewer.lines().any(|line| line.starts_with("model =")));
}

#[test]
fn codex_toml_effort_max_maps_to_xhigh() {
    let builder = subagent_for_codex(BUILDER, "builder");
    assert!(builder.contains("model_reasoning_effort = \"xhigh\""));
    assert!(!builder.contains("[features]"));
}

#[test]
fn codex_disables_shell_without_bash() {
    let source = "---\ndescription: d\ntools: Read, Edit\n---\nbody\n";
    assert!(subagent_for_codex(source, "demo").contains("shell_tool = false"));
    let with_bash = "---\ndescription: d\ntools: Read, Bash\n---\nbody\n";
    assert!(!subagent_for_codex(with_bash, "demo").contains("shell_tool"));
    let wildcard = "---\ndescription: d\ntools: *\n---\nbody\n";
    assert!(!subagent_for_codex(wildcard, "demo").contains("shell_tool"));
}

#[test]
fn codex_body_with_triple_quotes_is_escaped() {
    let source = "---\ndescription: d\n---\nUse ''' carefully \"here\"\n";
    let toml = subagent_for_codex(source, "demo");
    assert!(toml.contains(
        "developer_instructions = \"Use ''' carefully \\\"here\\\"\\n\""
    ));
    let parsed: toml::Value = toml::from_str(&toml).unwrap();
    assert_eq!(
        parsed["developer_instructions"].as_str(),
        Some("Use ''' carefully \"here\"\n")
    );
}

#[test]
fn codex_output_is_valid_toml() {
    let parsed: toml::Value = toml::from_str(&subagent_for_codex(REVIEWER, "reviewer")).unwrap();
    assert_eq!(parsed["name"].as_str(), Some("reviewer"));
    assert_eq!(parsed["features"]["shell_tool"].as_bool(), Some(false));
    assert!(
        parsed["developer_instructions"]
            .as_str()
            .unwrap()
            .ends_with("Follow the general rules.\n")
    );
}

#[test]
fn unknown_effort_is_dropped() {
    let source = "---\ndescription: d\neffort: extreme\ntools: Bash\n---\nbody";
    let toml = subagent_for_codex(source, "demo");
    assert!(!toml.contains("model_reasoning_effort"));
    assert!(toml.contains("developer_instructions = '''\nbody\n'''"));
}
