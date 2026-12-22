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
fn opencode_denies_ungranted_tools() {
    let reviewer = subagent_for_opencode(REVIEWER, "reviewer");
    assert!(reviewer.starts_with(
        "---\ndescription: \"Reviews the diff; use proactively before merging.\"\nmode: subagent\nsteps: 20\npermission:\n  edit: deny\n  bash: deny\n  webfetch: deny\n  websearch: deny\n---\n"
    ));
    assert!(reviewer.contains("Follow the general rules"));
    assert!(!reviewer.contains("model:"));
    assert!(!reviewer.contains(":::"));
}

#[test]
fn opencode_without_tools_grants_everything() {
    assert!(!subagent_for_opencode(BUILDER, "builder").contains("permission"));
}

#[test]
fn opencode_grants_listed_tools() {
    let source = "---\ndescription: d\ntools: Read, Write, WebSearch\n---\nbody";
    let output = subagent_for_opencode(source, "demo");
    assert!(output.contains("permission:\n  bash: deny\n  webfetch: deny\n---\nbody"));
}
