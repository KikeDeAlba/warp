use uuid::Uuid;

use super::*;

#[test]
fn account_name_rejects_separators_dots_and_trash() {
    for invalid in [
        "",
        ".",
        "..",
        ".trash",
        "acme/globex",
        "acme\\globex",
        "../acme",
        "Acme",
        "-acme",
        "_acme",
        "acme corp",
        "acmé",
    ] {
        assert!(
            AccountName::new(invalid).is_err(),
            "{invalid:?} should be rejected"
        );
    }
    assert!(AccountName::new("a".repeat(65)).is_err());
    for valid in [
        "acme",
        "globex-2",
        "initech.dev",
        "a_b",
        "0",
        &"a".repeat(64),
    ] {
        assert!(
            AccountName::new(valid).is_ok(),
            "{valid:?} should be accepted"
        );
    }
}

#[test]
fn brain_name_uses_the_same_rules() {
    assert!(BrainName::new("acme").is_ok());
    assert!(BrainName::new("../acme").is_err());
}

#[test]
fn names_deserialize_with_validation() {
    let ok: AccountName = serde_json::from_str("\"acme\"").unwrap();
    assert_eq!(ok.as_str(), "acme");
    assert!(serde_json::from_str::<AccountName>("\"../acme\"").is_err());
    assert_eq!(serde_json::to_string(&ok).unwrap(), "\"acme\"");
}

#[test]
fn session_id_formats_hyphenated_lowercase() {
    let id = SessionId(Uuid::from_u128(0x3F0C1E2A_5B6D_4E7F_8A9B_0C1D2E3F4A5B));
    assert_eq!(id.to_string(), "3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b");
}

#[test]
fn session_id_from_pane_uuid_bytes() {
    let uuid = Uuid::new_v4();
    assert_eq!(
        SessionId::from_pane_uuid(uuid.as_bytes()),
        Some(SessionId(uuid))
    );
    assert_eq!(SessionId::from_pane_uuid(&[1, 2, 3]), None);
}

#[test]
fn builtin_settings_keys_round_trip() {
    for agent in BuiltinAgent::all() {
        assert_eq!(
            BuiltinAgent::from_settings_key(agent.settings_key()),
            Some(agent)
        );
    }
    assert_eq!(BuiltinAgent::from_settings_key("unknown"), None);
}

#[test]
fn only_claude_and_codex_support_accounts() {
    let with_accounts: Vec<_> = BuiltinAgent::all()
        .filter(|agent| agent.supports_accounts())
        .collect();
    assert_eq!(
        with_accounts,
        vec![BuiltinAgent::Claude, BuiltinAgent::Codex]
    );
    assert_eq!(
        BuiltinAgent::Claude.account_env(),
        Some(("CLAUDE_CONFIG_DIR", "claude"))
    );
    assert_eq!(
        BuiltinAgent::Codex.account_env(),
        Some(("CODEX_HOME", "codex"))
    );
}

#[test]
fn agent_id_serializes_as_key_or_custom_prefix() {
    let builtin = AgentId::Builtin(BuiltinAgent::Claude);
    let custom = AgentId::Custom("globex-bot".to_owned());
    assert_eq!(serde_json::to_string(&builtin).unwrap(), "\"claude\"");
    assert_eq!(
        serde_json::to_string(&custom).unwrap(),
        "\"custom:globex-bot\""
    );
    assert_eq!(
        serde_json::from_str::<AgentId>("\"claude\"").unwrap(),
        builtin
    );
    assert_eq!(
        serde_json::from_str::<AgentId>("\"custom:globex-bot\"").unwrap(),
        custom
    );
    assert!("custom:".parse::<AgentId>().is_err());
    assert!("nope".parse::<AgentId>().is_err());
}

#[test]
fn skip_permissions_flags_match_each_cli() {
    assert_eq!(
        BuiltinAgent::Claude.skip_permissions_flag(),
        Some("--allow-dangerously-skip-permissions")
    );
    assert_eq!(
        BuiltinAgent::Codex.skip_permissions_flag(),
        Some("--dangerously-bypass-approvals-and-sandbox")
    );
    assert_eq!(
        BuiltinAgent::OpenCode.skip_permissions_flag(),
        Some("--auto")
    );
    assert_eq!(
        BuiltinAgent::Cursor.skip_permissions_flag(),
        Some("--force")
    );
    assert_eq!(
        BuiltinAgent::Antigravity.skip_permissions_flag(),
        Some("--dangerously-skip-permissions")
    );
    assert_eq!(BuiltinAgent::Gemini.skip_permissions_flag(), None);
}
