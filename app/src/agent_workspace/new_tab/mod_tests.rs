use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::agent_workspace::accounts::SetupStatus;

fn launcher(id: AgentId, display_name: &str, command: &str, supports_accounts: bool) -> Launcher {
    Launcher {
        id,
        display_name: display_name.to_owned(),
        command: command.to_owned(),
        supports_accounts,
        executable: None,
    }
}

fn account_name(name: &str) -> AccountName {
    AccountName::new(name).expect("valid account name")
}

fn account(name: &str, has_claude: bool, has_codex: bool) -> Account {
    Account {
        name: account_name(name),
        dir: PathBuf::from(format!("/Users/demo/.warp-oss/accounts/{name}")),
        has_claude,
        has_codex,
        setup: SetupStatus::Done,
    }
}

fn labels(entries: &[ChooserEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.label.as_str()).collect()
}

fn names(choices: &[AccountChoice]) -> Vec<&str> {
    choices
        .iter()
        .map(|choice| choice.account.as_str())
        .collect()
}

fn claude() -> Launcher {
    launcher(
        AgentId::Builtin(BuiltinAgent::Claude),
        "Claude Code",
        "claude",
        true,
    )
}

#[test]
fn menu_lists_one_entry_per_agent_in_launcher_order() {
    let launchers = vec![
        claude(),
        launcher(
            AgentId::Builtin(BuiltinAgent::OpenCode),
            "OpenCode",
            "opencode",
            false,
        ),
        launcher(
            AgentId::Custom("globex-bot".to_owned()),
            "Globex Bot",
            "globex-bot --tui",
            false,
        ),
    ];
    let accounts = vec![account("acme", true, true), account("globex", true, true)];

    let entries = chooser_entries(&launchers, &accounts, Some(&account_name("acme")));

    assert_eq!(
        labels(&entries),
        vec!["Claude Code", "OpenCode", "Globex Bot"]
    );
    assert!(
        !labels(&entries)
            .iter()
            .any(|label| label.contains("global"))
    );
}

#[test]
fn agent_with_several_accounts_has_submenu_default_first_and_marked() {
    let accounts = vec![
        account("acme", true, false),
        account("globex", true, false),
        account("initech", true, false),
    ];

    let entry = chooser_entry(&claude(), &accounts, Some(&account_name("globex")));

    assert!(entry.has_submenu());
    assert!(!entry.no_account);
    assert_eq!(names(&entry.accounts), vec!["globex", "acme", "initech"]);
    assert!(entry.accounts[0].is_default);
    assert!(!entry.accounts[1].is_default && !entry.accounts[2].is_default);
    assert_eq!(entry.spec.account, Some(account_name("globex")));
}

#[test]
fn accounts_are_filtered_by_the_agent_login_dir() {
    let codex = launcher(
        AgentId::Builtin(BuiltinAgent::Codex),
        "Codex",
        "codex",
        true,
    );
    let accounts = vec![
        account("acme", true, false),
        account("globex", false, true),
        account("initech", true, true),
    ];

    let claude_entry = chooser_entry(&claude(), &accounts, None);
    let codex_entry = chooser_entry(&codex, &accounts, None);

    assert_eq!(names(&claude_entry.accounts), vec!["acme", "initech"]);
    assert_eq!(names(&codex_entry.accounts), vec!["globex", "initech"]);
}

#[test]
fn without_a_default_the_click_launches_without_account() {
    let accounts = vec![account("acme", true, false), account("globex", true, false)];

    let entry = chooser_entry(&claude(), &accounts, None);

    assert!(entry.has_submenu());
    assert_eq!(entry.spec.account, None);
    assert!(entry.no_account);
}

#[test]
fn default_that_does_not_fit_the_agent_is_not_used() {
    let accounts = vec![
        account("acme", false, true),
        account("globex", true, false),
        account("initech", true, false),
    ];

    let entry = chooser_entry(&claude(), &accounts, Some(&account_name("acme")));

    assert_eq!(names(&entry.accounts), vec!["globex", "initech"]);
    assert!(entry.accounts.iter().all(|choice| !choice.is_default));
    assert_eq!(entry.spec.account, Some(account_name("globex")));
    assert!(!entry.no_account);
}

#[test]
fn single_fitting_account_is_used_directly_without_submenu() {
    let accounts = vec![account("acme", true, false), account("globex", false, true)];

    let entry = chooser_entry(&claude(), &accounts, Some(&account_name("globex")));

    assert!(!entry.has_submenu());
    assert!(!entry.no_account);
    assert_eq!(entry.spec.account, Some(account_name("acme")));
}

#[test]
fn account_capable_agent_without_accounts_launches_without_account() {
    let entry = chooser_entry(&claude(), &[], None);

    assert!(!entry.has_submenu());
    assert!(entry.no_account);
    assert_eq!(
        entry.spec,
        LaunchSpec::new(AgentId::Builtin(BuiltinAgent::Claude), None)
    );
}

#[test]
fn agent_without_account_support_ignores_accounts() {
    let gemini = launcher(
        AgentId::Builtin(BuiltinAgent::Gemini),
        "Gemini",
        "gemini",
        false,
    );
    let accounts = vec![account("acme", true, true), account("globex", true, true)];

    let entry = chooser_entry(&gemini, &accounts, Some(&account_name("acme")));

    assert!(entry.accounts.is_empty());
    assert!(!entry.no_account);
    assert_eq!(entry.spec.account, None);
}

#[test]
fn custom_agent_with_account_env_accepts_every_account() {
    let custom = launcher(
        AgentId::Custom("globex-bot".to_owned()),
        "Globex Bot",
        "globex-bot",
        true,
    );
    let accounts = vec![
        account("acme", false, false),
        account("globex", false, false),
    ];

    let entry = chooser_entry(&custom, &accounts, Some(&account_name("globex")));

    assert_eq!(names(&entry.accounts), vec!["globex", "acme"]);
    assert_eq!(entry.spec.account, Some(account_name("globex")));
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
