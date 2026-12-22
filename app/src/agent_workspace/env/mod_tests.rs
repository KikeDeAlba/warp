use uuid::Uuid;

use super::*;
use crate::agent_workspace::ids::{AccountName, BrainName};

const ROOT: &str = "/Users/demo/.warp-oss";
const SESSION_HEX: &str = "3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b";

fn session() -> SessionId {
    SessionId(Uuid::parse_str(SESSION_HEX).unwrap())
}

fn paths() -> WorkspacePaths {
    WorkspacePaths::new(ROOT)
}

fn acme() -> Option<AccountName> {
    Some(AccountName::new("acme").unwrap())
}

fn globex_bot() -> CustomAgent {
    CustomAgent {
        id: "globex-bot".to_owned(),
        name: "Globex Bot".to_owned(),
        command: "globex-bot --tui".to_owned(),
        detect: None,
        env: BTreeMap::new(),
        account_env: BTreeMap::from([(
            "GLOBEX_HOME".to_owned(),
            "{account_dir}/globex".to_owned(),
        )]),
    }
}

fn build(binding: &PaneBinding) -> HashMap<OsString, OsString> {
    let mut env = HashMap::new();
    build_session_env(session(), binding, &paths(), &[globex_bot()], |_| true).merge_into(&mut env);
    env
}

fn get<'a>(env: &'a HashMap<OsString, OsString>, key: &str) -> Option<&'a str> {
    env.get(&OsString::from(key))
        .and_then(|value| value.to_str())
}

#[test]
fn every_pane_gets_session_id_and_brains_file() {
    let env = build(&PaneBinding::default());
    assert_eq!(get(&env, GAZE_SESSION_ID_ENV), Some(SESSION_HEX));
    assert_eq!(
        get(&env, GAZE_BRAINS_FILE_ENV).map(str::to_owned),
        Some(format!("{ROOT}/brain_sessions/{SESSION_HEX}.json"))
    );
    assert_eq!(env.len(), 2);
}

#[test]
fn claude_account_sets_claude_config_dir_only() {
    let env = build(&PaneBinding {
        account: acme(),
        agent: Some(AgentId::Builtin(BuiltinAgent::Claude)),
        ..Default::default()
    });
    assert_eq!(
        get(&env, "CLAUDE_CONFIG_DIR").map(str::to_owned),
        Some(format!("{ROOT}/accounts/acme/claude"))
    );
    assert_eq!(get(&env, "CODEX_HOME"), None);
}

#[test]
fn codex_account_sets_codex_home_only() {
    let env = build(&PaneBinding {
        account: acme(),
        agent: Some(AgentId::Builtin(BuiltinAgent::Codex)),
        ..Default::default()
    });
    assert_eq!(
        get(&env, "CODEX_HOME").map(str::to_owned),
        Some(format!("{ROOT}/accounts/acme/codex"))
    );
    assert_eq!(get(&env, "CLAUDE_CONFIG_DIR"), None);
}

#[test]
fn terminal_with_default_account_sets_both() {
    let env = build(&PaneBinding {
        account: acme(),
        agent: None,
        ..Default::default()
    });
    assert!(get(&env, "CLAUDE_CONFIG_DIR").is_some());
    assert!(get(&env, "CODEX_HOME").is_some());
}

#[test]
fn global_login_agents_get_no_account_env() {
    for agent in [
        BuiltinAgent::OpenCode,
        BuiltinAgent::Cursor,
        BuiltinAgent::Antigravity,
        BuiltinAgent::Gemini,
    ] {
        let env = build(&PaneBinding {
            account: acme(),
            agent: Some(AgentId::Builtin(agent)),
            ..Default::default()
        });
        assert_eq!(env.len(), 2, "{agent:?} should only get session variables");
    }
    let without_account = build(&PaneBinding {
        agent: Some(AgentId::Builtin(BuiltinAgent::Claude)),
        ..Default::default()
    });
    assert_eq!(get(&without_account, "CLAUDE_CONFIG_DIR"), None);
}

#[test]
fn custom_agent_account_env_substitutes_account_dir() {
    let env = build(&PaneBinding {
        account: acme(),
        agent: Some(AgentId::Custom("globex-bot".to_owned())),
        extra_env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "tui".to_owned())]),
        ..Default::default()
    });
    assert_eq!(
        get(&env, "GLOBEX_HOME").map(str::to_owned),
        Some(format!("{ROOT}/accounts/acme/globex"))
    );
    assert_eq!(get(&env, "GLOBEX_MODE"), Some("tui"));
    assert_eq!(get(&env, "CLAUDE_CONFIG_DIR"), None);

    let unknown = build(&PaneBinding {
        account: acme(),
        agent: Some(AgentId::Custom("initech".to_owned())),
        ..Default::default()
    });
    assert_eq!(unknown.len(), 2);
}

#[test]
fn caller_env_wins_for_account_vars() {
    let mut env = HashMap::from([
        (
            OsString::from("CLAUDE_CONFIG_DIR"),
            OsString::from("/Users/demo/custom"),
        ),
        (OsString::from("GLOBEX_MODE"), OsString::from("caller")),
    ]);
    build_session_env(
        session(),
        &PaneBinding {
            account: acme(),
            agent: Some(AgentId::Builtin(BuiltinAgent::Claude)),
            brains: vec![BrainName::new("acme").unwrap()],
            extra_env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "spec".to_owned())]),
        },
        &paths(),
        &[],
        |_| true,
    )
    .merge_into(&mut env);
    assert_eq!(get(&env, "CLAUDE_CONFIG_DIR"), Some("/Users/demo/custom"));
    assert_eq!(get(&env, "GLOBEX_MODE"), Some("caller"));
}

#[test]
fn session_vars_always_overwrite() {
    let mut env = HashMap::from([
        (OsString::from(GAZE_SESSION_ID_ENV), OsString::from("stale")),
        (
            OsString::from(GAZE_BRAINS_FILE_ENV),
            OsString::from("/tmp/x"),
        ),
    ]);
    build_session_env(session(), &PaneBinding::default(), &paths(), &[], |_| true)
        .merge_into(&mut env);
    assert_eq!(get(&env, GAZE_SESSION_ID_ENV), Some(SESSION_HEX));
    assert_ne!(get(&env, GAZE_BRAINS_FILE_ENV), Some("/tmp/x"));
}

#[test]
fn missing_account_dir_omits_account_vars() {
    let mut env = HashMap::new();
    build_session_env(
        session(),
        &PaneBinding {
            account: acme(),
            agent: None,
            ..Default::default()
        },
        &paths(),
        &[],
        |_| false,
    )
    .merge_into(&mut env);
    assert_eq!(get(&env, "CLAUDE_CONFIG_DIR"), None);
    assert_eq!(get(&env, "CODEX_HOME"), None);
    assert!(get(&env, GAZE_SESSION_ID_ENV).is_some());
}

#[test]
fn warp_session_id_is_left_to_warp() {
    assert_eq!(GAZE_SESSION_ID_ENV, "GAZE_SESSION_ID");
    let mut env = HashMap::from([(
        OsString::from("WARP_SESSION_ID"),
        OsString::from("warp-owned"),
    )]);
    build_session_env(session(), &PaneBinding::default(), &paths(), &[], |_| true)
        .merge_into(&mut env);
    assert_eq!(get(&env, "WARP_SESSION_ID"), Some("warp-owned"));
    assert_eq!(get(&env, GAZE_SESSION_ID_ENV), Some(SESSION_HEX));
}
