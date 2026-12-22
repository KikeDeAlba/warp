use super::*;

const REVIEWER: &str = "---
name: reviewer
description: Reviews the diff.
tools: Read, Grep, Glob
---

Review the diff.

::: agent antigravity
Use view_file.
:::
::: agent gemini
Gemini only.
:::
";

fn source(name: &str, markdown: &str) -> SubagentSource {
    SubagentSource {
        name: name.to_owned(),
        path: PathBuf::from(format!("/Users/demo/.warp-oss/agents/{name}.md")),
        markdown: markdown.to_owned(),
        errors: Vec::new(),
    }
}

#[test]
fn antigravity_maps_tools() {
    let output = subagent_for_antigravity(REVIEWER, "reviewer").unwrap();
    assert!(output.starts_with(
        "---\nname: reviewer\ndescription: \"Reviews the diff.\"\ntools: [view_file, list_dir, grep_search, find_by_name]\nmodel: inherit\n---\n"
    ));
    assert!(output.contains("Use view_file."));
    assert!(!output.contains("Gemini only."));
}

#[test]
fn antigravity_maps_every_known_tool_in_order() {
    let source = "---\ndescription: d\ntools: WebSearch, WebFetch, Write, MultiEdit, Edit, Bash, LS\n---\nbody";
    let output = subagent_for_antigravity(source, "demo").unwrap();
    assert!(output.contains(
        "tools: [list_dir, run_command, replace_file_content, multi_replace_file_content, write_to_file, read_url_content, search_web]"
    ));
}

#[test]
fn antigravity_without_tools_gets_every_tool() {
    let output = subagent_for_antigravity("---\ndescription: d\n---\nbody", "demo").unwrap();
    assert!(output.contains(&format!("tools: [{}]", TOOL_ORDER.join(", "))));
}

#[test]
fn antigravity_rejects_agents_without_a_known_tool() {
    let error =
        subagent_for_antigravity("---\ndescription: d\ntools: Skill\n---\nbody", "skiller")
            .unwrap_err();
    assert!(error.contains("no tool that exists in Antigravity"));
}

#[test]
fn plugin_contains_manifest_and_skips_unknown_tools() {
    let build = build_plugin(&[
        source("reviewer", REVIEWER),
        source("skiller", "---\ndescription: d\ntools: Skill\n---\nbody"),
    ]);
    let paths: Vec<_> = build.files.iter().map(|(path, _)| path.clone()).collect();
    assert_eq!(
        paths,
        vec![
            PathBuf::from("plugin.json"),
            PathBuf::from("agents").join("reviewer.md")
        ]
    );
    let manifest: serde_json::Value = serde_json::from_str(&build.files[0].1).unwrap();
    assert_eq!(manifest["name"], PLUGIN_NAME);
    assert_eq!(build.skipped.len(), 1);
    assert_eq!(build.skipped[0].0, "skiller");
}

#[test]
fn write_plugin_replaces_the_directory() {
    let dir = tempfile::tempdir().unwrap();
    let plugin_dir = dir.path().join("antigravity-plugin");
    fs::create_dir_all(plugin_dir.join("agents")).unwrap();
    fs::write(plugin_dir.join("agents").join("old.md"), "old").unwrap();

    let build = build_plugin(&[source("reviewer", REVIEWER)]);
    write_plugin(&plugin_dir, &build).unwrap();

    assert!(!plugin_dir.join("agents").join("old.md").exists());
    assert!(plugin_dir.join("agents").join("reviewer.md").exists());
    assert!(plugin_dir.join("plugin.json").exists());
}

#[test]
fn plugin_hash_follows_content() {
    let a = build_plugin(&[source("reviewer", REVIEWER)]);
    let b = build_plugin(&[source("reviewer", REVIEWER)]);
    let c = build_plugin(&[source("reviewer", "---\ndescription: changed\n---\nbody")]);
    assert_eq!(a.hash(), b.hash());
    assert_ne!(a.hash(), c.hash());
}
