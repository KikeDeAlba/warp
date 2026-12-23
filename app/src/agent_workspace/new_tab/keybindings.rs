use warpui::AppContext;
use warpui::keymap::macros::*;
use warpui::keymap::{EditableBinding, EnabledPredicate};

use super::NewTabTarget;
use crate::agent_workspace::agents::{is_any_builtin_detected, is_builtin_detected};
use crate::agent_workspace::ids::BuiltinAgent;
use crate::agent_workspace::workspace_actions::AgentWorkspaceAction;
use crate::workspace::WorkspaceAction;

pub struct NewTabBinding {
    pub name: &'static str,
    pub description: &'static str,
    pub target: NewTabTarget,
    pub enabled: EnabledPredicate,
}

pub fn new_tab_bindings() -> [NewTabBinding; 7] {
    [
        NewTabBinding {
            name: "agent_workspace:new_tab_claude",
            description: "New Claude Code tab",
            target: NewTabTarget::Builtin(BuiltinAgent::Claude),
            enabled: || is_builtin_detected(BuiltinAgent::Claude),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_codex",
            description: "New Codex tab",
            target: NewTabTarget::Builtin(BuiltinAgent::Codex),
            enabled: || is_builtin_detected(BuiltinAgent::Codex),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_opencode",
            description: "New OpenCode tab",
            target: NewTabTarget::Builtin(BuiltinAgent::OpenCode),
            enabled: || is_builtin_detected(BuiltinAgent::OpenCode),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_cursor",
            description: "New Cursor tab",
            target: NewTabTarget::Builtin(BuiltinAgent::Cursor),
            enabled: || is_builtin_detected(BuiltinAgent::Cursor),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_antigravity",
            description: "New Antigravity tab",
            target: NewTabTarget::Builtin(BuiltinAgent::Antigravity),
            enabled: || is_builtin_detected(BuiltinAgent::Antigravity),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_gemini",
            description: "New Gemini tab",
            target: NewTabTarget::Builtin(BuiltinAgent::Gemini),
            enabled: || is_builtin_detected(BuiltinAgent::Gemini),
        },
        NewTabBinding {
            name: "agent_workspace:new_tab_default",
            description: "New tab with the first agent in the new-tab menu",
            target: NewTabTarget::Default,
            enabled: is_any_builtin_detected,
        },
    ]
}

pub fn init(app: &mut AppContext) {
    app.register_editable_bindings(new_tab_bindings().map(|binding| {
        EditableBinding::new(
            binding.name,
            binding.description,
            WorkspaceAction::AgentWorkspace(AgentWorkspaceAction::NewTabFor(binding.target)),
        )
        .with_context_predicate(id!("Workspace"))
        .with_enabled(binding.enabled)
    }));
}

#[cfg(test)]
#[path = "keybindings_tests.rs"]
mod tests;
