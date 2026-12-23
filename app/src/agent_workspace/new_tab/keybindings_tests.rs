use std::collections::HashSet;

use super::*;

#[test]
fn one_binding_per_builtin_agent_plus_default() {
    let bindings = new_tab_bindings();
    let names: Vec<&str> = bindings.iter().map(|binding| binding.name).collect();

    assert_eq!(
        names,
        vec![
            "agent_workspace:new_tab_claude",
            "agent_workspace:new_tab_codex",
            "agent_workspace:new_tab_opencode",
            "agent_workspace:new_tab_cursor",
            "agent_workspace:new_tab_antigravity",
            "agent_workspace:new_tab_gemini",
            "agent_workspace:new_tab_default",
        ]
    );
    let builtin_targets: HashSet<BuiltinAgent> = bindings
        .iter()
        .filter_map(|binding| match binding.target {
            NewTabTarget::Builtin(agent) => Some(agent),
            NewTabTarget::Default => None,
        })
        .collect();
    assert_eq!(builtin_targets, BuiltinAgent::all().collect());
    assert_eq!(bindings[6].target, NewTabTarget::Default);
}

#[test]
fn binding_names_end_with_the_agent_settings_key() {
    for binding in new_tab_bindings() {
        if let NewTabTarget::Builtin(agent) = binding.target {
            assert_eq!(
                binding.name,
                format!("agent_workspace:new_tab_{}", agent.settings_key())
            );
        }
    }
}
