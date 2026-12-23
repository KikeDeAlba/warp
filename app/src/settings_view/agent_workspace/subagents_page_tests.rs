use std::path::PathBuf;

use super::*;
use crate::agent_workspace::rules::TargetOutcome;

fn result(target: SubagentTarget, scope: &str, outcome: TargetOutcome) -> SubagentResult {
    SubagentResult {
        target,
        scope: scope.to_owned(),
        subagent: "reviewer".to_owned(),
        path: PathBuf::from("/Users/demo/.claude/agents/reviewer.md"),
        outcome,
    }
}

#[test]
fn result_summary_lists_each_destination() {
    let results = [
        result(SubagentTarget::Claude, "acme", TargetOutcome::Written),
        result(
            SubagentTarget::Codex,
            "global",
            TargetOutcome::Failed("exists and not managed by Warp".to_owned()),
        ),
    ];
    assert_eq!(
        result_summary(results.iter()),
        "Claude Code · acme: Written\nCodex · global: Failed: exists and not managed by Warp"
    );
}

#[test]
fn result_summary_without_results() {
    assert_eq!(result_summary(std::iter::empty()), "Not synced yet");
}

fn source(name: &str, description: &str) -> SubagentSource {
    SubagentSource {
        name: name.to_owned(),
        path: PathBuf::from(format!("/tmp/agents/{name}.md")),
        markdown: format!("---\nname: {name}\ndescription: {description}\n---\nbody\n"),
        errors: Vec::new(),
    }
}

#[test]
fn query_matches_name_or_description_ignoring_case() {
    let reviewer = source("reviewer", "Reviews Globex diffs");
    assert!(matches_query(&reviewer, ""));
    assert!(matches_query(&reviewer, "  "));
    assert!(matches_query(&reviewer, "REVIEW"));
    assert!(matches_query(&reviewer, "globex"));
    assert!(!matches_query(&reviewer, "initech"));
    assert_eq!(source_description(&reviewer), "Reviews Globex diffs");
}

#[test]
fn list_counter_shows_filtered_counts() {
    assert_eq!(list_counter(3, 3), "3 subagents");
    assert_eq!(list_counter(1, 3), "1 of 3 subagents");
}
