use super::claude::json_string;
use super::source::parse_subagent;
use crate::agent_workspace::rules::render::RenderAgent;

const WRITE_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// OpenCode agent markdown with `mode: subagent` and denied permissions for the tools the source
/// does not grant.
pub fn subagent_for_opencode(markdown: &str, fallback_name: &str) -> String {
    let agent = parse_subagent(markdown, RenderAgent::OpenCode, fallback_name);
    let mut header = vec![
        "---".to_owned(),
        format!("description: {}", json_string(&agent.description)),
        "mode: subagent".to_owned(),
    ];
    if let Some(turns) = agent.max_turns {
        header.push(format!("steps: {turns}"));
    }
    let denied: Vec<&str> = [
        ("edit", WRITE_TOOLS),
        ("bash", &["Bash"][..]),
        ("webfetch", &["WebFetch"][..]),
        ("websearch", &["WebSearch"][..]),
    ]
    .into_iter()
    .filter(|(_, tools)| !agent.allows(tools))
    .map(|(key, _)| key)
    .collect();
    if !denied.is_empty() {
        header.push("permission:".to_owned());
        header.extend(denied.iter().map(|key| format!("  {key}: deny")));
    }
    header.push("---".to_owned());
    format!("{}\n{}", header.join("\n"), agent.body)
}

#[cfg(test)]
#[path = "opencode_tests.rs"]
mod tests;
