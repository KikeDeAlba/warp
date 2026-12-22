use std::sync::LazyLock;

use regex::Regex;

use super::source::parse_subagent;
use crate::agent_workspace::rules::render::RenderAgent;

static PLAIN_UNSAFE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[-?:,\[\]{}#&*!|>'"%@`\s]|: | #|\s$"#).expect("valid yaml scalar regex")
});

/// Claude Code subagent markdown: a rebuilt frontmatter with the known fields and the body
/// rendered for Claude.
pub fn subagent_for_claude(markdown: &str, fallback_name: &str) -> String {
    let agent = parse_subagent(markdown, RenderAgent::Claude, fallback_name);
    let mut header = vec![
        "---".to_owned(),
        format!("name: {}", yaml_scalar(&agent.name)),
        format!("description: {}", yaml_scalar(&agent.description)),
    ];
    if let Some(tools) = &agent.tools {
        header.push(format!("tools: {}", yaml_scalar(&tools.join(", "))));
    }
    if let Some(model) = &agent.model {
        header.push(format!("model: {}", yaml_scalar(model)));
    }
    if let Some(effort) = &agent.effort {
        header.push(format!("effort: {}", yaml_scalar(effort)));
    }
    if let Some(turns) = agent.max_turns {
        header.push(format!("maxTurns: {turns}"));
    }
    header.push("---".to_owned());
    format!("{}\n{}", header.join("\n"), agent.body)
}

/// A YAML scalar for `value`: plain when safe, otherwise single or double quoted, and a JSON
/// string as the last resort.
pub fn yaml_scalar(value: &str) -> String {
    if !PLAIN_UNSAFE.is_match(value) && !value.is_empty() {
        return value.to_owned();
    }
    if !value.contains('\'') {
        return format!("'{value}'");
    }
    if !value.contains('"') && !value.contains('\\') {
        return format!("\"{value}\"");
    }
    json_string(value)
}

pub fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
}

#[cfg(test)]
#[path = "claude_tests.rs"]
mod tests;
