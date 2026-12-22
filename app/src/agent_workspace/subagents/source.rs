use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::agent_workspace::ids::is_valid_name;
use crate::agent_workspace::rules::render::{RenderAgent, parse_frontmatter, render_for_agent};

/// Frontmatter keys a subagent source may use.
pub const KNOWN_FIELDS: &[&str] = &[
    "name",
    "description",
    "tools",
    "model",
    "effort",
    "maxTurns",
];
pub const KNOWN_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
pub const MAX_TURNS_LIMIT: u32 = 500;

pub const SUBAGENT_TEMPLATE: &str = "---
name: {name}
description: Describe when the main agent should delegate to this subagent.
tools: Read, Grep, Glob
---

You are a focused subagent. Explain what you do and what you return.

::: agent claude
Instructions only Claude Code sees.
:::
";

/// A subagent rendered for one agent CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subagent {
    pub name: String,
    pub description: String,
    /// `None` when the source grants every tool.
    pub tools: Option<Vec<String>>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub max_turns: Option<u32>,
    pub body: String,
}

impl Subagent {
    /// Whether the subagent may use any of `tools`.
    pub fn allows(&self, tools: &[&str]) -> bool {
        match &self.tools {
            None => true,
            Some(granted) => {
                granted.iter().any(|tool| tool == "*")
                    || tools.iter().any(|tool| granted.iter().any(|g| g == tool))
            }
        }
    }
}

/// Renders `markdown` for `agent` and parses its frontmatter. `fallback_name` is used when the
/// source has no `name`.
pub fn parse_subagent(markdown: &str, agent: RenderAgent, fallback_name: &str) -> Subagent {
    let frontmatter = parse_frontmatter(&render_for_agent(markdown, agent));
    let attribute = |key: &str| {
        frontmatter
            .attributes
            .get(key)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    };
    let tools = attribute("tools").map(|tools| {
        tools
            .split(',')
            .map(str::trim)
            .filter(|tool| !tool.is_empty())
            .map(str::to_owned)
            .collect()
    });
    Subagent {
        name: attribute("name").unwrap_or(fallback_name).to_owned(),
        description: frontmatter
            .attributes
            .get("description")
            .cloned()
            .unwrap_or_default(),
        tools,
        model: attribute("model").map(str::to_owned),
        effort: attribute("effort").map(str::to_owned),
        max_turns: attribute("maxTurns")
            .and_then(parse_leading_int)
            .filter(|turns| *turns > 0),
        body: frontmatter.body,
    }
}

fn parse_leading_int(value: &str) -> Option<u32> {
    let digits: String = value
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// A `<name>.md` file of the subagents folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentSource {
    pub name: String,
    pub path: PathBuf,
    pub markdown: String,
    /// Problems that keep the subagent from being written anywhere.
    pub errors: Vec<String>,
}

impl SubagentSource {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Reads every `*.md` file of `dir`, sorted by name. A missing folder has no subagents.
pub fn load_sources(dir: &Path) -> io::Result<Vec<SubagentSource>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut sources = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let Some(name) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        let source = match fs::read_to_string(&path) {
            Ok(markdown) => {
                let errors = validate_source(&name, &markdown);
                SubagentSource {
                    name,
                    path,
                    markdown,
                    errors,
                }
            }
            Err(err) => SubagentSource {
                name,
                path,
                markdown: String::new(),
                errors: vec![format!("cannot be read: {err}")],
            },
        };
        sources.push(source);
    }
    sources.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(sources)
}

/// Checks a source as every agent CLI sees it. The name becomes a file name in each CLI, so it
/// must be a valid workspace name and match the file name.
pub fn validate_source(file_stem: &str, markdown: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let normalized = markdown.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") || !normalized[4..].contains("\n---") {
        return vec!["missing frontmatter".to_owned()];
    }
    if !is_valid_name(file_stem) {
        errors.push(
            "file name must use lowercase letters, digits, '.', '_' or '-' (1-64 characters)"
                .to_owned(),
        );
    }
    for agent in [
        RenderAgent::Claude,
        RenderAgent::Codex,
        RenderAgent::OpenCode,
        RenderAgent::Antigravity,
    ] {
        let frontmatter = parse_frontmatter(&render_for_agent(markdown, agent));
        for key in frontmatter.attributes.keys() {
            let message = format!(
                "unknown frontmatter key \"{key}\"; use {}",
                KNOWN_FIELDS.join(", ")
            );
            if !KNOWN_FIELDS.contains(&key.as_str()) && !errors.contains(&message) {
                errors.push(message);
            }
        }
        let subagent = parse_subagent(markdown, agent, file_stem);
        let mut push = |message: String| {
            if !errors.contains(&message) {
                errors.push(message);
            }
        };
        if subagent.name != file_stem {
            push(format!(
                "name \"{}\" must match the file name \"{file_stem}\"",
                subagent.name
            ));
        }
        if subagent.description.trim().is_empty() {
            push("description is required".to_owned());
        }
        if let Some(effort) = &subagent.effort
            && !KNOWN_EFFORTS.contains(&effort.as_str())
        {
            push(format!(
                "effort must be one of {}",
                KNOWN_EFFORTS.join(", ")
            ));
        }
        if let Some(turns) = frontmatter.attributes.get("maxTurns")
            && !turns
                .parse::<u32>()
                .is_ok_and(|turns| (1..=MAX_TURNS_LIMIT).contains(&turns))
        {
            push(format!(
                "maxTurns must be an integer from 1 to {MAX_TURNS_LIMIT}"
            ));
        }
        if subagent.tools.as_ref().is_some_and(Vec::is_empty) {
            push("tools is empty; list at least one tool or drop the key".to_owned());
        }
        if subagent.body.trim().is_empty() {
            push("body is empty".to_owned());
        }
    }
    errors
}

/// The first `new-subagent[-N].md` path that does not exist in `dir`.
pub fn new_subagent_path(dir: &Path) -> PathBuf {
    let mut index = 1;
    loop {
        let name = if index == 1 {
            "new-subagent".to_owned()
        } else {
            format!("new-subagent-{index}")
        };
        let path = dir.join(format!("{name}.md"));
        if !path.exists() {
            return path;
        }
        index += 1;
    }
}

/// Creates a subagent source from [`SUBAGENT_TEMPLATE`] at the first free name and returns it.
pub fn create_subagent_source(dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = new_subagent_path(dir);
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("new-subagent");
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    io::Write::write_all(
        &mut options.open(&path)?,
        SUBAGENT_TEMPLATE.replace("{name}", name).as_bytes(),
    )?;
    Ok(path)
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
