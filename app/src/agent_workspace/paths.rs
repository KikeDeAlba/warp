use std::path::{Path, PathBuf};

use super::ids::{AccountName, SessionId};

/// Filesystem layout of the agent workspace, rooted at the channel's Warp home config directory
/// (`~/.warp-oss` on the OSS channel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePaths {
    root: PathBuf,
}

impl WorkspacePaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn from_app() -> Option<Self> {
        warp_core::paths::warp_home_config_dir().map(Self::new)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn accounts_dir(&self) -> PathBuf {
        self.root.join("accounts")
    }

    pub fn account_dir(&self, account: &AccountName) -> PathBuf {
        self.accounts_dir().join(account.as_str())
    }

    pub fn accounts_trash_dir(&self) -> PathBuf {
        self.accounts_dir().join(".trash")
    }

    pub fn rules_source(&self) -> PathBuf {
        self.root.join("rules").join("RULES.md")
    }

    pub fn subagents_source_dir(&self) -> PathBuf {
        self.root.join("agents")
    }

    pub fn brain_sessions_dir(&self) -> PathBuf {
        self.root.join("brain_sessions")
    }

    pub fn brain_session_file(&self, session: SessionId) -> PathBuf {
        self.brain_sessions_dir().join(format!("{session}.json"))
    }

    /// Holds sync manifests and last results.
    pub fn sync_state_dir(&self) -> PathBuf {
        self.root.join("state").join("agent_workspace")
    }

    pub fn antigravity_plugin_dir(&self) -> PathBuf {
        self.root.join("build").join("antigravity-plugin")
    }
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
