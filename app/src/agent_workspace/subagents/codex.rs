use super::claude::json_string;
use super::source::parse_subagent;
use crate::agent_workspace::rules::render::RenderAgent;

/// Codex custom agent TOML.
pub fn subagent_for_codex(markdown: &str, fallback_name: &str) -> String {
    let agent = parse_subagent(markdown, RenderAgent::Codex, fallback_name);
    let mut lines = vec![
        format!("name = {}", json_string(&agent.name)),
        format!("description = {}", json_string(&agent.description)),
    ];
    if let Some(effort) = agent.effort.as_deref().and_then(codex_effort) {
        lines.push(format!("model_reasoning_effort = {}", json_string(effort)));
    }
    lines.push(format!(
        "developer_instructions = {}",
        toml_text(&agent.body)
    ));
    if !agent.allows(&["Bash"]) {
        lines.extend([
            String::new(),
            "[features]".to_owned(),
            "shell_tool = false".to_owned(),
        ]);
    }
    format!("{}\n", lines.join("\n"))
}

fn codex_effort(effort: &str) -> Option<&'static str> {
    match effort {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "max" => Some("xhigh"),
        _ => None,
    }
}

/// A TOML multi-line literal string, or a basic string when the text contains `'''`.
fn toml_text(value: &str) -> String {
    if value.contains("'''") {
        return json_string(value);
    }
    if value.ends_with('\n') {
        format!("'''\n{value}'''")
    } else {
        format!("'''\n{value}\n'''")
    }
}

#[cfg(test)]
#[path = "codex_tests.rs"]
mod tests;
