use std::collections::{BTreeMap, HashMap};

use enum_iterator::Sequence;
use serde::{Deserialize, Serialize};
use settings::macros::define_settings_group;
use settings::{SupportedPlatforms, SyncToCloud};

use super::ids::{AccountName, BrainName};

/// A user-defined agent launcher.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(description = "A custom agent CLI offered in the new-tab chooser.")]
pub struct CustomAgent {
    /// Unique slug generated from the name on create.
    pub id: String,
    pub name: String,
    /// Run in the shell exactly as typed.
    pub command: String,
    /// Executable looked up to decide whether the agent is installed. Defaults to the first word
    /// of `command`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Values may contain `{account_dir}`, replaced by the selected account's directory.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub account_env: BTreeMap<String, String>,
}

impl CustomAgent {
    pub fn detect_executable(&self) -> Option<&str> {
        self.detect
            .as_deref()
            .or_else(|| self.command.split_whitespace().next())
    }

    pub fn supports_accounts(&self) -> bool {
        !self.account_env.is_empty()
    }
}

impl settings_value::SettingsValue for CustomAgent {}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Sequence, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(description = "An agent CLI that receives the general rules file.")]
pub enum RulesTarget {
    Claude,
    Codex,
    OpenCode,
    Gemini,
}

impl settings_value::SettingsValue for RulesTarget {}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Sequence, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(description = "An agent CLI that receives the synced subagents.")]
pub enum SubagentTarget {
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}

impl settings_value::SettingsValue for SubagentTarget {}

define_settings_group!(AgentWorkspaceSettings, settings: [
    default_account: AgentWorkspaceDefaultAccount {
        type: String,
        default: String::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.accounts.default",
        description: "Account used by Terminal tabs and agent tabs opened without one. Empty uses the global login.",
    },
    hidden_builtin_agents: AgentWorkspaceHiddenBuiltinAgents {
        type: Vec<String>,
        default: Vec::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.agents.hidden",
        description: "Built-in agents hidden from the new-tab menu.",
    },
    custom_agents: AgentWorkspaceCustomAgents {
        type: Vec<CustomAgent>,
        default: Vec::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.agents.custom",
        description: "Custom agent CLIs offered in the new-tab menu.",
    },
    skip_permissions: AgentWorkspaceSkipPermissions {
        type: HashMap<String, bool>,
        default: HashMap::default(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.agents.skip_permissions",
        description: "Per agent, whether it launches with its option to skip permission prompts. Missing agents default to true.",
    },
    extra_args: AgentWorkspaceExtraArgs {
        type: HashMap<String, String>,
        default: HashMap::default(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.agents.extra_args",
        description: "Per agent, extra command-line arguments appended when it launches, split like a shell would.",
    },
    default_brains: AgentWorkspaceDefaultBrains {
        type: Vec<String>,
        default: Vec::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.brains.default",
        description: "Gaze brains loaded in new panes. Empty means no memory.",
    },
    launch_ask_directory: AgentWorkspaceLaunchAskDirectory {
        type: bool,
        default: true,
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.launch.ask_directory",
        description: "Whether launching an agent tab asks for the directory it opens in.",
    },
    gaze_path: AgentWorkspaceGazePath {
        type: String,
        default: String::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.gaze.path",
        description: "Path to the gaze executable. Empty resolves gaze in the shell PATH.",
    },
    gaze_daemon_label: AgentWorkspaceGazeDaemonLabel {
        type: String,
        default: String::new(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.gaze.daemon_label",
        description: "launchd label of the gaze daemon, used by Restart daemon. Empty disables the button.",
    },
    rules_targets: AgentWorkspaceRulesTargets {
        type: Vec<RulesTarget>,
        default: enum_iterator::all::<RulesTarget>().collect(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.rules.targets",
        description: "Agent CLIs that receive the general rules file.",
    },
    rules_include_global: AgentWorkspaceRulesIncludeGlobal {
        type: bool,
        default: true,
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.rules.include_global",
        description: "Whether rules are also written to each CLI's global location.",
    },
    subagent_targets: AgentWorkspaceSubagentTargets {
        type: Vec<SubagentTarget>,
        default: enum_iterator::all::<SubagentTarget>().collect(),
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.subagents.targets",
        description: "Agent CLIs that receive the synced subagents.",
    },
    max_parallel_subagents: AgentWorkspaceMaxParallelSubagents {
        type: u32,
        default: DEFAULT_MAX_PARALLEL_SUBAGENTS,
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.subagents.max_parallel",
        description: "How many subagents an agent may run at once. Replaces {{max_parallel_subagents}} in RULES.md.",
    },
    auto_sync: AgentWorkspaceAutoSync {
        type: bool,
        default: true,
        supported_platforms: SupportedPlatforms::DESKTOP,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "agent_workspace.sync.auto",
        description: "Whether rules and subagents re-sync when their sources or accounts change.",
    },
]);

pub const DEFAULT_MAX_PARALLEL_SUBAGENTS: u32 = 5;
pub const MAX_PARALLEL_SUBAGENTS_RANGE: std::ops::RangeInclusive<u32> = 1..=20;

pub fn clamp_max_parallel_subagents(value: u32) -> u32 {
    value.clamp(
        *MAX_PARALLEL_SUBAGENTS_RANGE.start(),
        *MAX_PARALLEL_SUBAGENTS_RANGE.end(),
    )
}

/// Parses a stored default account. Empty or invalid values mean the global login.
pub fn parse_default_account(value: &str) -> Option<AccountName> {
    if value.is_empty() {
        return None;
    }
    match AccountName::new(value) {
        Ok(account) => Some(account),
        Err(_) => {
            log::warn!("Ignoring invalid agent workspace default account setting");
            None
        }
    }
}

/// Parses stored default brains, dropping invalid names and duplicates while keeping order.
pub fn parse_brain_list(values: &[String]) -> Vec<BrainName> {
    let mut brains: Vec<BrainName> = Vec::with_capacity(values.len());
    for value in values {
        match BrainName::new(value.as_str()) {
            Ok(brain) if !brains.contains(&brain) => brains.push(brain),
            Ok(_) => {}
            Err(_) => log::warn!("Ignoring invalid brain name in agent workspace settings"),
        }
    }
    brains
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
