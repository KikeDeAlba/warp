use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use std::{fs, io};

use command::r#async::Command;
use futures::future::{self, Either};
use sha2::{Digest as _, Sha256};
use warpui::r#async::Timer;

use super::source::{SubagentSource, parse_subagent};
use crate::agent_workspace::rules::render::RenderAgent;
use crate::util::path::{resolve_executable, resolve_executable_in_path};

pub const PLUGIN_NAME: &str = "warp";
pub const AGY_EXECUTABLE: &str = "agy";
const INSTALL_TIMEOUT: Duration = Duration::from_secs(60);

const TOOL_ORDER: &[&str] = &[
    "view_file",
    "list_dir",
    "grep_search",
    "find_by_name",
    "run_command",
    "replace_file_content",
    "multi_replace_file_content",
    "write_to_file",
    "read_url_content",
    "search_web",
];

fn mapped_tools(tool: &str) -> &'static [&'static str] {
    match tool {
        "Read" => &["view_file", "list_dir"],
        "Grep" => &["grep_search"],
        "Glob" => &["find_by_name"],
        "LS" => &["list_dir"],
        "Bash" => &["run_command"],
        "Edit" => &["replace_file_content"],
        "MultiEdit" => &["multi_replace_file_content"],
        "Write" => &["write_to_file"],
        "WebFetch" => &["read_url_content"],
        "WebSearch" => &["search_web"],
        _ => &[],
    }
}

/// Antigravity agent markdown, or the reason the subagent cannot run there (none of its tools
/// exists in Antigravity).
pub fn subagent_for_antigravity(markdown: &str, fallback_name: &str) -> Result<String, String> {
    let agent = parse_subagent(markdown, RenderAgent::Antigravity, fallback_name);
    let tools: Vec<&str> = match &agent.tools {
        Some(granted) if !granted.is_empty() && !granted.iter().any(|tool| tool == "*") => {
            let mapped: Vec<&str> = granted
                .iter()
                .flat_map(|tool| mapped_tools(tool).iter().copied())
                .collect();
            let tools: Vec<&str> = TOOL_ORDER
                .iter()
                .copied()
                .filter(|tool| mapped.contains(tool))
                .collect();
            if tools.is_empty() {
                return Err(format!(
                    "no tool that exists in Antigravity ({})",
                    granted.join(", ")
                ));
            }
            tools
        }
        _ => TOOL_ORDER.to_vec(),
    };
    let header = [
        "---".to_owned(),
        format!("name: {}", agent.name),
        format!(
            "description: {}",
            super::claude::json_string(&agent.description)
        ),
        format!("tools: [{}]", tools.join(", ")),
        "model: inherit".to_owned(),
        "---".to_owned(),
    ];
    Ok(format!("{}\n{}", header.join("\n"), agent.body))
}

/// The generated plugin: files relative to the plugin directory, and the subagents left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginBuild {
    pub files: Vec<(PathBuf, String)>,
    pub skipped: Vec<(String, String)>,
}

impl PluginBuild {
    /// Hash of every file, used to install the plugin only when it changed.
    pub fn hash(&self) -> String {
        let mut hasher = Sha256::new();
        for (path, content) in &self.files {
            hasher.update(path.to_string_lossy().as_bytes());
            hasher.update([0]);
            hasher.update(content.as_bytes());
            hasher.update([0]);
        }
        hex::encode(hasher.finalize())
    }
}

pub fn build_plugin(sources: &[SubagentSource]) -> PluginBuild {
    let mut build = PluginBuild::default();
    let manifest = serde_json::json!({
        "name": PLUGIN_NAME,
        "version": "1.0.0",
        "description": "Subagents synced by Warp",
    });
    build.files.push((
        PathBuf::from("plugin.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).unwrap_or_default()
        ),
    ));
    for source in sources.iter().filter(|source| source.is_valid()) {
        match subagent_for_antigravity(&source.markdown, &source.name) {
            Ok(content) => build.files.push((
                PathBuf::from("agents").join(format!("{}.md", source.name)),
                content,
            )),
            Err(reason) => build.skipped.push((source.name.clone(), reason)),
        }
    }
    build
}

/// Replaces `dir` with the plugin files.
pub fn write_plugin(dir: &Path, build: &PluginBuild) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    for (relative, content) in &build.files {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
    }
    Ok(())
}

pub fn resolve_agy(path_env: Option<&str>) -> Option<PathBuf> {
    let resolved = match path_env {
        Some(path) => resolve_executable_in_path(AGY_EXECUTABLE, OsStr::new(path)),
        None => resolve_executable(AGY_EXECUTABLE),
    };
    resolved.map(|path| path.into_owned())
}

/// Runs `agy plugin install <dir>` with a timeout.
pub async fn install_plugin(
    agy: PathBuf,
    dir: PathBuf,
    path_env: Option<String>,
) -> Result<(), String> {
    let mut command = Command::new(&agy);
    command
        .arg("plugin")
        .arg("install")
        .arg(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(path_env) = &path_env {
        command.env("PATH", path_env);
    }
    let output = command.output();
    let timer = Timer::after(INSTALL_TIMEOUT);
    futures::pin_mut!(output);
    futures::pin_mut!(timer);
    match future::select(output, timer).await {
        Either::Left((Ok(output), _)) if output.status.success() => Ok(()),
        Either::Left((Ok(output), _)) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            log::debug!("agy plugin install stderr: {}", stderr.trim());
            Err(format!(
                "agy plugin install exited with {}",
                output
                    .status
                    .code()
                    .map_or_else(|| "a signal".to_owned(), |code| code.to_string())
            ))
        }
        Either::Left((Err(err), _)) => Err(format!("could not run agy: {err}")),
        Either::Right(_) => Err("agy plugin install timed out".to_owned()),
    }
}

#[cfg(test)]
#[path = "antigravity_tests.rs"]
mod tests;
