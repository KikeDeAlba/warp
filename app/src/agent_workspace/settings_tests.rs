use super::*;

#[test]
fn custom_agent_detect_defaults_to_first_word() {
    let agent: CustomAgent = toml::from_str(
        r#"
        id = "globex-bot"
        name = "Globex Bot"
        command = "globex-bot --tui"
        account_env = { GLOBEX_HOME = "{account_dir}/globex" }
        "#,
    )
    .unwrap();
    assert_eq!(agent.detect_executable(), Some("globex-bot"));
    assert!(agent.supports_accounts());
    assert!(agent.env.is_empty());

    let explicit = CustomAgent {
        detect: Some("initech".to_owned()),
        ..agent
    };
    assert_eq!(explicit.detect_executable(), Some("initech"));
}

#[test]
fn targets_serialize_snake_case() {
    assert_eq!(
        serde_json::to_string(&RulesTarget::OpenCode).unwrap(),
        "\"open_code\""
    );
    assert_eq!(
        serde_json::to_string(&SubagentTarget::Antigravity).unwrap(),
        "\"antigravity\""
    );
}

#[test]
fn default_account_empty_or_invalid_is_global_login() {
    assert_eq!(parse_default_account(""), None);
    assert_eq!(parse_default_account("../acme"), None);
    assert_eq!(
        parse_default_account("acme"),
        Some(AccountName::new("acme").unwrap())
    );
}

#[test]
fn brain_list_drops_invalid_and_duplicates_keeping_order() {
    let values = ["globex", "acme", "../x", "globex"].map(str::to_owned);
    let brains: Vec<String> = parse_brain_list(&values)
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(brains, vec!["globex", "acme"]);
}

#[test]
fn max_parallel_subagents_is_clamped() {
    assert_eq!(clamp_max_parallel_subagents(0), 1);
    assert_eq!(clamp_max_parallel_subagents(5), 5);
    assert_eq!(clamp_max_parallel_subagents(99), 20);
}
