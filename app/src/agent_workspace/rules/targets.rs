use std::path::{Path, PathBuf};

use super::render::RenderAgent;
use crate::agent_workspace::ids::AccountName;
use crate::agent_workspace::settings::RulesTarget;

/// User-level configuration directories of the agent CLIs outside any account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalLocations {
    pub claude_dir: PathBuf,
    pub codex_dir: PathBuf,
    pub opencode_dir: PathBuf,
    pub gemini_dir: PathBuf,
}

impl GlobalLocations {
    pub fn from_home(home: &Path) -> Self {
        Self {
            claude_dir: home.join(".claude"),
            codex_dir: home.join(".codex"),
            opencode_dir: home.join(".config").join("opencode"),
            gemini_dir: home.join(".gemini"),
        }
    }

    pub fn from_env() -> Option<Self> {
        dirs::home_dir().map(|home| Self::from_home(&home))
    }
}

/// An account directory that receives per-account destinations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountLocation {
    pub name: AccountName,
    pub dir: PathBuf,
}

impl AccountLocation {
    pub fn claude_dir(&self) -> PathBuf {
        self.dir.join("claude")
    }

    pub fn codex_dir(&self) -> PathBuf {
        self.dir.join("codex")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DestinationScope {
    Account(AccountName),
    Global,
}

impl DestinationScope {
    pub fn label(&self) -> String {
        match self {
            DestinationScope::Account(name) => name.as_str().to_owned(),
            DestinationScope::Global => "global".to_owned(),
        }
    }

    /// Warp creates missing parent directories only inside accounts it manages; a global
    /// destination whose CLI directory does not exist is skipped.
    pub fn creates_parent(&self) -> bool {
        matches!(self, DestinationScope::Account(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesDestination {
    pub target: RulesTarget,
    pub agent: RenderAgent,
    pub scope: DestinationScope,
    pub path: PathBuf,
    /// The account folder for account destinations, which must not be left through symlinks.
    pub account_dir: Option<PathBuf>,
}

pub fn render_agent_for(target: RulesTarget) -> RenderAgent {
    match target {
        RulesTarget::Claude => RenderAgent::Claude,
        RulesTarget::Codex => RenderAgent::Codex,
        RulesTarget::OpenCode => RenderAgent::OpenCode,
        RulesTarget::Gemini => RenderAgent::Gemini,
    }
}

/// Every rules file to write, accounts first, filtered by the enabled targets.
pub fn rules_destinations(
    accounts: &[AccountLocation],
    global: Option<&GlobalLocations>,
    targets: &[RulesTarget],
) -> Vec<RulesDestination> {
    let mut destinations = Vec::new();
    let mut push = |target: RulesTarget, scope: DestinationScope, path: PathBuf| {
        if targets.contains(&target) {
            let account_dir = match &scope {
                DestinationScope::Account(_) => {
                    path.parent().and_then(Path::parent).map(Path::to_path_buf)
                }
                DestinationScope::Global => None,
            };
            destinations.push(RulesDestination {
                target,
                agent: render_agent_for(target),
                scope,
                path,
                account_dir,
            });
        }
    };
    for account in accounts {
        let scope = DestinationScope::Account(account.name.clone());
        push(
            RulesTarget::Claude,
            scope.clone(),
            account.claude_dir().join("CLAUDE.md"),
        );
        push(
            RulesTarget::Codex,
            scope,
            account.codex_dir().join("AGENTS.md"),
        );
    }
    if let Some(global) = global {
        push(
            RulesTarget::Claude,
            DestinationScope::Global,
            global.claude_dir.join("CLAUDE.md"),
        );
        push(
            RulesTarget::Codex,
            DestinationScope::Global,
            global.codex_dir.join("AGENTS.md"),
        );
        push(
            RulesTarget::OpenCode,
            DestinationScope::Global,
            global.opencode_dir.join("AGENTS.md"),
        );
        push(
            RulesTarget::Gemini,
            DestinationScope::Global,
            global.gemini_dir.join("GEMINI.md"),
        );
    }
    destinations
}

pub fn rules_target_label(target: RulesTarget) -> &'static str {
    match target {
        RulesTarget::Claude => "Claude Code",
        RulesTarget::Codex => "Codex",
        RulesTarget::OpenCode => "OpenCode",
        RulesTarget::Gemini => "Gemini and Antigravity",
    }
}

#[cfg(test)]
#[path = "targets_tests.rs"]
mod tests;
