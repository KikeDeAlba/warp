use std::fmt;
use std::str::FromStr;

use enum_iterator::Sequence;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::terminal::cli_agent::CLIAgent;

const MAX_NAME_LEN: usize = 64;
const CUSTOM_AGENT_PREFIX: &str = "custom:";

/// Identifies one terminal pane across restarts: the pane's persisted `terminal_panes.uuid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn from_pane_uuid(bytes: &[u8]) -> Option<Self> {
        Uuid::from_slice(bytes).ok().map(Self)
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.hyphenated())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid name {0:?}: use 1-64 lowercase letters, digits, '.', '_' or '-', starting with a letter or digit"
)]
pub struct InvalidName(pub String);

/// Whether `name` matches `^[a-z0-9][a-z0-9._-]{0,63}$`. Such a name can never contain a path
/// separator, be `.`/`..`, or start with a dot.
pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    name.len() <= MAX_NAME_LEN
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

macro_rules! validated_name {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn new(name: impl Into<String>) -> Result<Self, InvalidName> {
                let name = name.into();
                if is_valid_name(&name) {
                    Ok(Self(name))
                } else {
                    Err(InvalidName(name))
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidName;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

validated_name!(
    /// Name of a folder under `accounts/`.
    AccountName
);

validated_name!(
    /// Name of a gaze brain.
    BrainName
);

/// Agent CLIs that Warp knows how to launch and configure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Sequence)]
pub enum BuiltinAgent {
    Claude,
    Codex,
    OpenCode,
    Cursor,
    Antigravity,
    Gemini,
}

impl BuiltinAgent {
    pub fn all() -> impl Iterator<Item = Self> {
        enum_iterator::all::<Self>()
    }

    pub fn executable(self) -> &'static str {
        match self {
            BuiltinAgent::Claude => "claude",
            BuiltinAgent::Codex => "codex",
            BuiltinAgent::OpenCode => "opencode",
            BuiltinAgent::Cursor => "agent",
            BuiltinAgent::Antigravity => "agy",
            BuiltinAgent::Gemini => "gemini",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            BuiltinAgent::Claude => "Claude Code",
            BuiltinAgent::Codex => "Codex",
            BuiltinAgent::OpenCode => "OpenCode",
            BuiltinAgent::Cursor => "Cursor",
            BuiltinAgent::Antigravity => "Antigravity",
            BuiltinAgent::Gemini => "Gemini",
        }
    }

    pub fn launch_command(self) -> &'static str {
        self.executable()
    }

    pub fn skip_permissions_flag(self) -> Option<&'static str> {
        match self {
            BuiltinAgent::Claude => Some("--allow-dangerously-skip-permissions"),
            BuiltinAgent::Codex => Some("--dangerously-bypass-approvals-and-sandbox"),
            BuiltinAgent::OpenCode => Some("--auto"),
            BuiltinAgent::Cursor => Some("--force"),
            BuiltinAgent::Antigravity => Some("--dangerously-skip-permissions"),
            BuiltinAgent::Gemini => None,
        }
    }

    /// The variable that points this agent at an account, and the account subdirectory it
    /// points to. `None` means the agent only uses its global login.
    pub fn account_env(self) -> Option<(&'static str, &'static str)> {
        match self {
            BuiltinAgent::Claude => Some(("CLAUDE_CONFIG_DIR", "claude")),
            BuiltinAgent::Codex => Some(("CODEX_HOME", "codex")),
            BuiltinAgent::OpenCode
            | BuiltinAgent::Cursor
            | BuiltinAgent::Antigravity
            | BuiltinAgent::Gemini => None,
        }
    }

    pub fn supports_accounts(self) -> bool {
        self.account_env().is_some()
    }

    pub fn cli_agent(self) -> CLIAgent {
        match self {
            BuiltinAgent::Claude => CLIAgent::Claude,
            BuiltinAgent::Codex => CLIAgent::Codex,
            BuiltinAgent::OpenCode => CLIAgent::OpenCode,
            BuiltinAgent::Cursor => CLIAgent::CursorCli,
            BuiltinAgent::Antigravity => CLIAgent::Antigravity,
            BuiltinAgent::Gemini => CLIAgent::Gemini,
        }
    }

    pub fn settings_key(self) -> &'static str {
        match self {
            BuiltinAgent::Claude => "claude",
            BuiltinAgent::Codex => "codex",
            BuiltinAgent::OpenCode => "opencode",
            BuiltinAgent::Cursor => "cursor",
            BuiltinAgent::Antigravity => "antigravity",
            BuiltinAgent::Gemini => "gemini",
        }
    }

    pub fn from_settings_key(key: &str) -> Option<Self> {
        Self::all().find(|agent| agent.settings_key() == key)
    }
}

/// An agent a pane was launched with. Serialized as the builtin's settings key (`"claude"`) or
/// `"custom:<id>"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AgentId {
    Builtin(BuiltinAgent),
    Custom(String),
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgentId::Builtin(agent) => f.write_str(agent.settings_key()),
            AgentId::Custom(id) => write!(f, "{CUSTOM_AGENT_PREFIX}{id}"),
        }
    }
}

impl FromStr for AgentId {
    type Err = InvalidName;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some(id) = value.strip_prefix(CUSTOM_AGENT_PREFIX) {
            return if id.is_empty() {
                Err(InvalidName(value.to_owned()))
            } else {
                Ok(AgentId::Custom(id.to_owned()))
            };
        }
        BuiltinAgent::from_settings_key(value)
            .map(AgentId::Builtin)
            .ok_or_else(|| InvalidName(value.to_owned()))
    }
}

impl Serialize for AgentId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for AgentId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
#[path = "ids_tests.rs"]
mod tests;
