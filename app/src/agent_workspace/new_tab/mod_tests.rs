use std::collections::BTreeMap;

use super::*;
use crate::agent_workspace::ids::BuiltinAgent;

fn launcher(id: AgentId, display_name: &str, command: &str, supports_accounts: bool) -> Launcher {
    Launcher {
        id,
        display_name: display_name.to_owned(),
        command: command.to_owned(),
        supports_accounts,
        executable: None,
    }
}

fn account(name: &str) -> AccountName {
    AccountName::new(name).expect("valid account name")
}

fn labels(entries: &[ChooserEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.label.as_str()).collect()
}

#[test]
fn menu_lists_agents_then_custom_in_launcher_order() {
    let launchers = vec![
        launcher(
            AgentId::Builtin(BuiltinAgent::OpenCode),
            "OpenCode",
            "opencode",
            false,
        ),
        launcher(
            AgentId::Builtin(BuiltinAgent::Gemini),
            "Gemini",
            "gemini",
            false,
        ),
        launcher(
            AgentId::Custom("globex-bot".to_owned()),
            "Globex Bot",
            "globex-bot --tui",
            false,
        ),
    ];

    let entries = chooser_entries(&launchers, &[], None);

    assert_eq!(labels(&entries), vec!["OpenCode", "Gemini", "Globex Bot"]);
}

#[test]
fn account_capable_agent_listed_per_account_default_first_then_global() {
    let launchers = vec![launcher(
        AgentId::Builtin(BuiltinAgent::Claude),
        "Claude Code",
        "claude",
        true,
    )];
    let accounts = vec![account("acme"), account("globex")];

    let entries = chooser_entries(&launchers, &accounts, Some(&account("globex")));

    assert_eq!(
        labels(&entries),
        vec![
            "Claude Code — globex",
            "Claude Code — acme",
            "Claude Code — global"
        ]
    );
    assert_eq!(entries[0].spec.account, Some(account("globex")));
    assert_eq!(entries[1].spec.account, Some(account("acme")));
    assert_eq!(entries[2].spec.account, None);
}

#[test]
fn account_capable_agent_without_accounts_is_listed_once_with_global_login() {
    let launchers = vec![launcher(
        AgentId::Builtin(BuiltinAgent::Codex),
        "Codex",
        "codex",
        true,
    )];

    let entries = chooser_entries(&launchers, &[], None);

    assert_eq!(labels(&entries), vec!["Codex"]);
    assert_eq!(
        entries[0].spec,
        LaunchSpec::new(AgentId::Builtin(BuiltinAgent::Codex), None)
    );
}

#[test]
fn agent_without_account_support_ignores_accounts() {
    let launchers = vec![launcher(
        AgentId::Builtin(BuiltinAgent::Gemini),
        "Gemini",
        "gemini",
        false,
    )];

    let entries = chooser_entries(&launchers, &[account("acme")], Some(&account("acme")));

    assert_eq!(labels(&entries), vec!["Gemini"]);
    assert_eq!(entries[0].spec.account, None);
}

#[test]
fn unknown_default_account_keeps_store_order() {
    let launchers = vec![launcher(
        AgentId::Builtin(BuiltinAgent::Claude),
        "Claude Code",
        "claude",
        true,
    )];
    let accounts = vec![account("acme"), account("globex")];

    let entries = chooser_entries(&launchers, &accounts, Some(&account("initech")));

    assert_eq!(
        labels(&entries),
        vec![
            "Claude Code — acme",
            "Claude Code — globex",
            "Claude Code — global"
        ]
    );
}

#[test]
fn builtin_entries_use_cli_agent_icon_and_custom_entries_a_generic_icon() {
    let launchers = vec![
        launcher(
            AgentId::Builtin(BuiltinAgent::Claude),
            "Claude Code",
            "claude",
            false,
        ),
        launcher(
            AgentId::Custom("globex-bot".to_owned()),
            "Globex Bot",
            "globex-bot",
            false,
        ),
    ];

    let entries = chooser_entries(&launchers, &[], None);

    assert_eq!(entries[0].icon, Icon::ClaudeLogo);
    assert_eq!(entries[1].icon, Icon::Terminal);
}

#[test]
fn custom_agent_env_comes_from_the_matching_custom_agent() {
    let custom_agents = vec![CustomAgent {
        id: "globex-bot".to_owned(),
        name: "Globex Bot".to_owned(),
        command: "globex-bot --tui".to_owned(),
        detect: None,
        env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "demo".to_owned())]),
        account_env: BTreeMap::new(),
    }];

    let env = custom_agent_env(&AgentId::Custom("globex-bot".to_owned()), &custom_agents);

    assert_eq!(
        env,
        BTreeMap::from([("GLOBEX_MODE".to_owned(), "demo".to_owned())])
    );
}

#[test]
fn builtin_and_unknown_custom_agents_have_no_extra_env() {
    let custom_agents = vec![CustomAgent {
        id: "globex-bot".to_owned(),
        name: "Globex Bot".to_owned(),
        command: "globex-bot".to_owned(),
        detect: None,
        env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "demo".to_owned())]),
        account_env: BTreeMap::new(),
    }];

    assert_eq!(
        custom_agent_env(&AgentId::Builtin(BuiltinAgent::Claude), &custom_agents),
        BTreeMap::new()
    );
    assert_eq!(
        custom_agent_env(&AgentId::Custom("acme-bot".to_owned()), &custom_agents),
        BTreeMap::new()
    );
}

#[test]
fn launch_modal_opens_for_brains_or_directory_choices() {
    let spec = LaunchSpec::new(AgentId::Builtin(BuiltinAgent::Claude), None);
    assert!(should_open_launch_modal(&spec, true, false));
    assert!(should_open_launch_modal(&spec, false, true));
    assert!(!should_open_launch_modal(&spec, false, false));

    let chosen = LaunchSpec {
        brains: Some(Vec::new()),
        cwd: Some(std::path::PathBuf::from("/Users/demo/acme")),
        ..spec
    };
    assert!(!should_open_launch_modal(&chosen, true, true));
}
