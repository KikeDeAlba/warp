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
