use std::path::{Path, PathBuf};
use std::{fs, io};

use chrono::{DateTime, Local};

use crate::agent_workspace::fs_util::write_atomic;
use crate::agent_workspace::ids::is_valid_name;
use crate::agent_workspace::rules::render::{
    RenderAgent, has_agent_blocks, is_simple_frontmatter_line, parse_frontmatter, render_for_agent,
};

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
pub const KNOWN_TOOLS: &[&str] = &[
    "Read",
    "Grep",
    "Glob",
    "Edit",
    "Write",
    "Bash",
    "WebFetch",
    "WebSearch",
    "Agent",
    "NotebookEdit",
    "TodoWrite",
    "Skill",
];
pub const MODEL_SUGGESTIONS: &[&str] = &["inherit", "sonnet", "opus", "haiku"];
pub const TRASH_DIR: &str = ".trash";
const SOURCE_FILE_MODE: u32 = 0o644;
const FORM_BODY_TEMPLATE: &str =
    "You are a focused subagent. Explain what you do and what you return.\n";
const FORM_DESCRIPTION_TEMPLATE: &str =
    "Describe when the main agent should delegate to this subagent.";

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubagentForm {
    pub name: String,
    pub description: String,
    pub tools: Option<Vec<String>>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub max_turns: Option<u32>,
    pub body: String,
}

impl SubagentForm {
    pub fn template(dir: &Path) -> Self {
        let name = new_subagent_path(dir)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("new-subagent")
            .to_owned();
        Self {
            name,
            description: FORM_DESCRIPTION_TEMPLATE.to_owned(),
            tools: Some(vec![
                "Read".to_owned(),
                "Grep".to_owned(),
                "Glob".to_owned(),
            ]),
            model: None,
            effort: None,
            max_turns: None,
            body: FORM_BODY_TEMPLATE.to_owned(),
        }
    }

    pub fn from_markdown(markdown: &str, fallback_name: &str) -> Result<Self, String> {
        let normalized = markdown.replace("\r\n", "\n");
        let Some(after_open) = normalized.strip_prefix("---\n") else {
            return Err("missing frontmatter".to_owned());
        };
        let Some(end) = after_open.find("\n---") else {
            return Err("missing frontmatter".to_owned());
        };
        if has_agent_blocks(&after_open[..end]) {
            return Err("the frontmatter has per-agent blocks; edit the .md file".to_owned());
        }
        if let Some((index, _)) = after_open[..end]
            .split('\n')
            .enumerate()
            .find(|(_, line)| !line.trim().is_empty() && !is_simple_frontmatter_line(line))
        {
            return Err(format!(
                "line {} of the frontmatter is not a simple \"key: value\" pair; edit the .md file",
                index + 2
            ));
        }
        let frontmatter = parse_frontmatter(&normalized);
        if let Some(key) = frontmatter
            .attributes
            .keys()
            .find(|key| !KNOWN_FIELDS.contains(&key.as_str()))
        {
            return Err(format!(
                "unknown frontmatter key \"{key}\"; edit the .md file"
            ));
        }
        let attribute = |key: &str| {
            frontmatter
                .attributes
                .get(key)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
        };
        let max_turns =
            match attribute("maxTurns") {
                Some(value) => Some(value.parse::<u32>().map_err(|_| {
                    format!("maxTurns \"{value}\" is not a number; edit the .md file")
                })?),
                None => None,
            };
        Ok(Self {
            name: attribute("name").unwrap_or(fallback_name).to_owned(),
            description: attribute("description").unwrap_or_default().to_owned(),
            tools: attribute("tools").map(split_tools),
            model: attribute("model").map(str::to_owned),
            effort: attribute("effort").map(str::to_owned),
            max_turns,
            body: frontmatter.body.trim_start_matches('\n').to_owned(),
        })
    }

    pub fn to_markdown(&self) -> String {
        let mut lines = vec![
            "---".to_owned(),
            format!("name: {}", frontmatter_value(&self.name)),
            format!("description: {}", frontmatter_value(&self.description)),
        ];
        if let Some(tools) = &self.tools {
            lines.push(format!("tools: {}", frontmatter_value(&tools.join(", "))));
        }
        if let Some(model) = self
            .model
            .as_deref()
            .filter(|model| !model.trim().is_empty())
        {
            lines.push(format!("model: {}", frontmatter_value(model)));
        }
        if let Some(effort) = self
            .effort
            .as_deref()
            .filter(|effort| !effort.trim().is_empty())
        {
            lines.push(format!("effort: {}", frontmatter_value(effort)));
        }
        if let Some(turns) = self.max_turns {
            lines.push(format!("maxTurns: {turns}"));
        }
        lines.push("---".to_owned());
        let body = self.body.replace("\r\n", "\n");
        let body = body.trim_start_matches('\n').trim_end();
        format!("{}\n\n{body}\n", lines.join("\n"))
    }

    pub fn validate(&self) -> Vec<String> {
        if self.name.trim().is_empty() {
            return vec!["name is required".to_owned()];
        }
        validate_source(&self.name, &self.to_markdown())
    }
}

pub fn split_tools(tools: &str) -> Vec<String> {
    tools
        .split(',')
        .map(str::trim)
        .filter(|tool| !tool.is_empty())
        .map(str::to_owned)
        .collect()
}

fn frontmatter_value(value: &str) -> String {
    let value = value.replace(['\r', '\n'], " ");
    let value = value.trim();
    let quote = |c: char| c == '"' || c == '\'';
    if value.starts_with(quote) || value.ends_with(quote) {
        format!("\"{value}\"")
    } else {
        value.to_owned()
    }
}

pub fn save_subagent_form(
    dir: &Path,
    previous: Option<&Path>,
    form: &SubagentForm,
) -> io::Result<PathBuf> {
    let errors = form.validate();
    if !errors.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            errors.join("; "),
        ));
    }
    let path = dir.join(format!("{}.md", form.name));
    if previous != Some(path.as_path()) && path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("a subagent named \"{}\" already exists", form.name),
        ));
    }
    fs::create_dir_all(dir)?;
    write_atomic(&path, form.to_markdown().as_bytes(), SOURCE_FILE_MODE)?;
    if let Some(previous) = previous.filter(|previous| *previous != path.as_path()) {
        match fs::remove_file(previous) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                if let Err(revert) = fs::remove_file(&path) {
                    log::warn!("Could not revert the renamed subagent copy: {revert}");
                }
                return Err(err);
            }
        }
    }
    Ok(path)
}

pub fn duplicate_name(dir: &Path, name: &str) -> String {
    let mut index = 1;
    loop {
        let suffix = if index == 1 {
            "-copy".to_owned()
        } else {
            format!("-copy-{index}")
        };
        let base: String = name
            .chars()
            .take(64usize.saturating_sub(suffix.len()))
            .collect();
        let candidate = format!("{}{suffix}", base.trim_end_matches(['-', '.', '_']));
        if !dir.join(format!("{candidate}.md")).exists() {
            return candidate;
        }
        index += 1;
    }
}

pub fn valid_subagent_name(raw: &str) -> String {
    let mapped: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed: String = mapped
        .trim_start_matches(['-', '.', '_'])
        .chars()
        .take(64)
        .collect();
    if is_valid_name(&trimmed) {
        trimmed
    } else {
        "subagent".to_owned()
    }
}

pub fn duplicate_subagent(dir: &Path, path: &Path) -> io::Result<PathBuf> {
    let markdown = fs::read_to_string(path)?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subagent");
    let name = duplicate_name(dir, &valid_subagent_name(stem));
    let copy = rename_in_frontmatter(&markdown, &name);
    let target = dir.join(format!("{name}.md"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    io::Write::write_all(&mut options.open(&target)?, copy.as_bytes())?;
    Ok(target)
}

fn rename_in_frontmatter(markdown: &str, name: &str) -> String {
    let normalized = markdown.replace("\r\n", "\n");
    let Some(after_open) = normalized.strip_prefix("---\n") else {
        return normalized;
    };
    let Some(end) = after_open.find("\n---") else {
        return normalized;
    };
    let (header, rest) = after_open.split_at(end);
    let mut replaced = false;
    let lines: Vec<String> = header
        .split('\n')
        .map(|line| {
            if !replaced && line.starts_with("name:") {
                replaced = true;
                format!("name: {}", frontmatter_value(name))
            } else {
                line.to_owned()
            }
        })
        .collect();
    let header = if replaced {
        lines.join("\n")
    } else {
        format!("name: {}\n{header}", frontmatter_value(name))
    };
    format!("---\n{header}{rest}")
}

pub fn trash_subagent(dir: &Path, path: &Path, now: DateTime<Local>) -> io::Result<PathBuf> {
    let trash = dir.join(TRASH_DIR);
    fs::create_dir_all(&trash)?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subagent");
    let stamp = now.format("%Y%m%dT%H%M%S");
    let mut target = trash.join(format!("{stem}-{stamp}.md"));
    let mut index = 2;
    while target.exists() {
        target = trash.join(format!("{stem}-{stamp}-{index}.md"));
        index += 1;
    }
    fs::rename(path, &target)?;
    Ok(target)
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
