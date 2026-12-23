use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

static OPENER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^:::\s*agent\s+(.+?)\s*$").expect("valid opener regex"));
static CLOSER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^:::\s*$").expect("valid closer regex"));
static BLANK_RUNS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\n{3,}").expect("valid blank run regex"));
static FRONTMATTER_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z0-9_-]+):\s*(.*)$").expect("valid frontmatter regex"));

pub fn is_simple_frontmatter_line(line: &str) -> bool {
    match FRONTMATTER_LINE.captures(line) {
        Some(captures) => {
            let value = captures[2].trim();
            !(value.starts_with('|') || value.starts_with('>') || value.starts_with('#'))
        }
        None => false,
    }
}

pub const MAX_PARALLEL_SUBAGENTS_PLACEHOLDER: &str = "{{max_parallel_subagents}}";

pub fn substitute_placeholders(text: &str, max_parallel_subagents: u32) -> String {
    text.replace(
        MAX_PARALLEL_SUBAGENTS_PLACEHOLDER,
        &max_parallel_subagents.to_string(),
    )
}

/// An agent CLI a source file is rendered for. `::: agent` blocks name agents by
/// [`RenderAgent::names`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderAgent {
    Claude,
    Codex,
    OpenCode,
    Cursor,
    /// Gemini's memory file, which Antigravity also reads.
    Gemini,
    /// Antigravity subagents.
    Antigravity,
}

impl RenderAgent {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            RenderAgent::Claude => &["claude"],
            RenderAgent::Codex => &["codex"],
            RenderAgent::OpenCode => &["opencode"],
            RenderAgent::Cursor => &["cursor"],
            RenderAgent::Gemini => &["gemini", "antigravity", "agy"],
            RenderAgent::Antigravity => &["antigravity", "agy"],
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            RenderAgent::Claude => "Claude Code",
            RenderAgent::Codex => "Codex",
            RenderAgent::OpenCode => "OpenCode",
            RenderAgent::Cursor => "Cursor",
            RenderAgent::Gemini => "Gemini",
            RenderAgent::Antigravity => "Antigravity",
        }
    }

    fn matches(self, target: &str) -> bool {
        self.names()
            .iter()
            .any(|name| name.eq_ignore_ascii_case(target))
    }
}

/// Whether `text` has at least one `::: agent …` opener line.
pub fn has_agent_blocks(text: &str) -> bool {
    normalize_newlines(text)
        .split('\n')
        .any(|line| OPENER.is_match(line))
}

/// Keeps the text outside `::: agent` blocks plus the blocks that apply to `agent`, drops the
/// marker lines and collapses runs of blank lines.
pub fn render_for_agent(source: &str, agent: RenderAgent) -> String {
    let source = normalize_newlines(source);
    let mut output: Vec<&str> = Vec::new();
    let mut keep: Option<bool> = None;
    for line in source.split('\n') {
        if keep.is_none()
            && let Some(captures) = OPENER.captures(line)
        {
            keep = Some(block_applies(&captures[1], agent));
            continue;
        }
        if keep.is_some() && CLOSER.is_match(line) {
            keep = None;
            continue;
        }
        if keep == Some(false) {
            continue;
        }
        output.push(line);
    }
    BLANK_RUNS
        .replace_all(&output.join("\n"), "\n\n")
        .into_owned()
}

fn block_applies(targets: &str, agent: RenderAgent) -> bool {
    let targets: Vec<&str> = targets
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|name| !name.is_empty())
        .collect();
    let negated: Vec<&str> = targets
        .iter()
        .filter_map(|name| name.strip_prefix('!'))
        .collect();
    let positive: Vec<&str> = targets
        .iter()
        .copied()
        .filter(|name| !name.starts_with('!'))
        .collect();
    if negated.iter().any(|name| agent.matches(name)) {
        return false;
    }
    if positive.is_empty() {
        true
    } else {
        positive.iter().any(|name| agent.matches(name))
    }
}

fn normalize_newlines(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        std::borrow::Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Flat `key: value` frontmatter delimited by `---` lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frontmatter {
    pub attributes: BTreeMap<String, String>,
    pub body: String,
}

/// Parses a leading `---` block of `key: value` lines. Surrounding quotes are stripped from
/// values; lines that are not `key: value` are ignored. Without a complete block the whole text
/// is the body.
pub fn parse_frontmatter(text: &str) -> Frontmatter {
    let text = normalize_newlines(text);
    let Some(after_open) = text.strip_prefix("---\n") else {
        return Frontmatter {
            attributes: BTreeMap::new(),
            body: text.into_owned(),
        };
    };
    let Some(end) = after_open.find("\n---") else {
        return Frontmatter {
            attributes: BTreeMap::new(),
            body: text.into_owned(),
        };
    };
    let mut attributes = BTreeMap::new();
    for line in after_open[..end].split('\n') {
        if let Some(captures) = FRONTMATTER_LINE.captures(line) {
            attributes.insert(
                captures[1].to_owned(),
                strip_quotes(&captures[2]).to_owned(),
            );
        }
    }
    let rest = &after_open[end + "\n---".len()..];
    Frontmatter {
        attributes,
        body: rest.strip_prefix('\n').unwrap_or(rest).to_owned(),
    }
}

fn strip_quotes(value: &str) -> &str {
    let value = value
        .strip_prefix('"')
        .or_else(|| value.strip_prefix('\''))
        .unwrap_or(value);
    value
        .strip_suffix('"')
        .or_else(|| value.strip_suffix('\''))
        .unwrap_or(value)
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
