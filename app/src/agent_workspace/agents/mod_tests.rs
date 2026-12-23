use std::path::Path;

use warpui::{App, ModelHandle};

use super::detect::DetectionResult;
use super::*;
use crate::test_util::settings::initialize_settings_for_tests;

fn custom(id: &str, name: &str) -> CustomAgent {
    CustomAgent {
        id: id.to_owned(),
        name: name.to_owned(),
        command: format!("{id} --tui"),
        detect: None,
        env: BTreeMap::new(),
        account_env: BTreeMap::new(),
    }
}

fn found(name: &str) -> DetectionState {
    DetectionState::Found(Path::new("/Users/demo/bin").join(name))
}

fn all_found() -> HashMap<BuiltinAgent, DetectionState> {
    BuiltinAgent::all()
        .map(|agent| (agent, found(agent.executable())))
        .collect()
}

fn ids(launchers: &[Launcher]) -> Vec<String> {
    launchers.iter().map(|l| l.id.to_string()).collect()
}

#[test]
fn launcher_order_is_builtin_then_custom() {
    let custom_agents = [custom("globex-bot", "Globex Bot"), custom("acme", "Acme")];
    let custom_detection = HashMap::from([
        (
            "globex-bot".to_owned(),
            Some(PathBuf::from("/Users/demo/bin/globex-bot")),
        ),
        ("acme".to_owned(), None),
    ]);
    let mut detection = all_found();
    detection.insert(BuiltinAgent::OpenCode, DetectionState::NotFound);
    detection.insert(BuiltinAgent::Gemini, DetectionState::Pending);

    let launchers = build_launchers(&detection, &custom_detection, &[], &custom_agents);

    assert_eq!(
        ids(&launchers),
        vec![
            "claude",
            "codex",
            "cursor",
            "antigravity",
            "custom:globex-bot"
        ]
    );
    assert!(launchers[0].supports_accounts);
    assert!(!launchers[2].supports_accounts);
    assert_eq!(launchers[2].command, "agent");
    assert_eq!(launchers[4].display_name, "Globex Bot");
    assert_eq!(launchers[4].command, "globex-bot --tui");
}

#[test]
fn hidden_builtins_are_not_launchers() {
    let launchers = build_launchers(
        &all_found(),
        &HashMap::new(),
        &["codex".to_owned(), "gemini".to_owned()],
        &[],
    );
    assert_eq!(
        ids(&launchers),
        vec!["claude", "opencode", "cursor", "antigravity"]
    );
}

#[test]
fn custom_agent_with_account_env_supports_accounts() {
    let mut agent = custom("globex-bot", "Globex Bot");
    agent.account_env =
        BTreeMap::from([("GLOBEX_HOME".to_owned(), "{account_dir}/globex".to_owned())]);
    let detection = HashMap::from([(
        "globex-bot".to_owned(),
        Some(PathBuf::from("/Users/demo/bin/globex-bot")),
    )]);

    let launchers = build_launchers(&HashMap::new(), &detection, &[], &[agent]);

    assert_eq!(launchers.len(), 1);
    assert!(launchers[0].supports_accounts);
}

#[test]
fn custom_agent_ids_are_unique_slugs() {
    let existing = [
        custom("globex-bot", "Globex Bot"),
        custom("globex-bot-2", "x"),
    ];
    assert_eq!(custom_agent_id("Acme  Agent!", &[]), "acme-agent");
    assert_eq!(custom_agent_id("Globex Bot", &existing), "globex-bot-3");
    assert_eq!(custom_agent_id("***", &[]), "agent");
}

#[test]
fn env_entries_parse_and_round_trip() {
    let env = parse_env_entries("GLOBEX_HOME={account_dir}/globex; MODE = fast\nEMPTY=").unwrap();
    assert_eq!(
        env,
        BTreeMap::from([
            ("EMPTY".to_owned(), String::new()),
            ("GLOBEX_HOME".to_owned(), "{account_dir}/globex".to_owned()),
            ("MODE".to_owned(), "fast".to_owned()),
        ])
    );
    assert_eq!(parse_env_entries(&format_env_entries(&env)).unwrap(), env);
}

#[test]
fn env_entries_reject_invalid_input() {
    assert_eq!(
        parse_env_entries("NOVALUE"),
        Err(CustomAgentError::InvalidEnvEntry("NOVALUE".to_owned()))
    );
    assert_eq!(
        parse_env_entries("1BAD=x"),
        Err(CustomAgentError::InvalidEnvKey("1BAD".to_owned()))
    );
}

#[test]
fn draft_builds_custom_agent() {
    let draft = CustomAgentDraft {
        id: None,
        name: " Globex Bot ".to_owned(),
        command: "globex-bot --tui".to_owned(),
        detect: String::new(),
        env: "MODE=fast".to_owned(),
        account_env: "GLOBEX_HOME={account_dir}/globex".to_owned(),
    };

    let agent = draft.build(&[]).unwrap();

    assert_eq!(agent.id, "globex-bot");
    assert_eq!(agent.name, "Globex Bot");
    assert_eq!(agent.detect, None);
    assert_eq!(agent.detect_executable(), Some("globex-bot"));
    assert!(agent.supports_accounts());
    assert_eq!(
        CustomAgentDraft::from_agent(&agent).build(&[]).unwrap(),
        agent
    );
}

#[test]
fn draft_requires_name_and_command() {
    let draft = CustomAgentDraft {
        name: "Acme".to_owned(),
        ..Default::default()
    };
    assert_eq!(draft.build(&[]), Err(CustomAgentError::MissingCommand));
    assert_eq!(
        CustomAgentDraft::default().build(&[]),
        Err(CustomAgentError::MissingName)
    );
}

fn setup(app: &mut App) -> ModelHandle<AgentRegistry> {
    initialize_settings_for_tests(app);
    app.add_singleton_model(|_| AgentRegistry::new())
}

#[test]
fn registry_launchers_follow_settings_and_detection() {
    App::test((), |mut app| async move {
        let registry = setup(&mut app);
        registry.update(&mut app, |registry, ctx| {
            registry.save_custom_agent(custom("globex-bot", "Globex Bot"), ctx);
            registry.apply_detection(
                DetectionResult {
                    builtins: all_found(),
                    custom: HashMap::from([(
                        "globex-bot".to_owned(),
                        Some(PathBuf::from("/Users/demo/bin/globex-bot")),
                    )]),
                },
                ctx,
            );
            registry.set_builtin_visible(BuiltinAgent::Gemini, false, ctx);
        });

        let launchers = registry.read(&app, |registry, ctx| registry.launchers(ctx));
        let gemini_visible = registry.read(&app, |registry, ctx| {
            registry.is_builtin_visible(BuiltinAgent::Gemini, ctx)
        });

        assert!(!gemini_visible);
        let hidden_launcher = registry.read(&app, |registry, ctx| {
            registry.launcher_for(&AgentId::Builtin(BuiltinAgent::Gemini), ctx)
        });
        assert_eq!(
            hidden_launcher.map(|launcher| launcher.command),
            Some("gemini".to_owned())
        );
        assert_eq!(
            ids(&launchers),
            vec![
                "claude",
                "codex",
                "opencode",
                "cursor",
                "antigravity",
                "custom:globex-bot"
            ]
        );

        registry.update(&mut app, |registry, ctx| {
            registry.set_builtin_visible(BuiltinAgent::Gemini, true, ctx);
            registry.delete_custom_agent("globex-bot", ctx);
        });
        let custom_agents = registry.read(&app, |_, ctx| custom_agents(ctx));
        assert!(custom_agents.is_empty());
    });
}

#[test]
fn detected_mask_has_only_found_agents() {
    let detection = HashMap::from([
        (
            BuiltinAgent::Claude,
            DetectionState::Found(PathBuf::from("/Users/demo/bin/claude")),
        ),
        (BuiltinAgent::Codex, DetectionState::NotFound),
        (BuiltinAgent::Gemini, DetectionState::Pending),
    ]);

    let mask = detected_mask(&detection);

    assert_eq!(mask, 1 << (BuiltinAgent::Claude as u32));
    assert_eq!(detected_mask(&HashMap::new()), 0);
}

#[test]
fn skip_permissions_default_to_true_per_agent() {
    let map = HashMap::from([("codex".to_owned(), false), ("claude".to_owned(), true)]);

    assert!(skip_permissions_enabled(
        &map,
        &AgentId::Builtin(BuiltinAgent::Claude)
    ));
    assert!(!skip_permissions_enabled(
        &map,
        &AgentId::Builtin(BuiltinAgent::Codex)
    ));
    assert!(skip_permissions_enabled(
        &map,
        &AgentId::Builtin(BuiltinAgent::Gemini)
    ));
}

#[test]
fn extra_args_are_trimmed_validated_and_cleared_when_empty() {
    assert_eq!(
        normalize_extra_args("  --model opus  "),
        Ok(Some("--model opus".to_owned()))
    );
    assert_eq!(normalize_extra_args("   "), Ok(None));
    assert!(normalize_extra_args("--name 'Acme").is_err());
}

#[test]
fn launch_options_are_stored_per_agent_in_settings() {
    App::test((), |mut app| async move {
        let registry = setup(&mut app);
        let claude = AgentId::Builtin(BuiltinAgent::Claude);
        let custom = AgentId::Custom("globex-bot".to_owned());

        let saved = registry.update(&mut app, |registry, ctx| {
            registry.set_skip_permissions(&claude, false, ctx);
            registry.set_extra_args(&custom, " --tui ", ctx)
        });
        let rejected = registry.update(&mut app, |registry, ctx| {
            registry.set_extra_args(&claude, "--name 'Acme", ctx)
        });

        assert_eq!(saved, Ok(()));
        assert!(rejected.is_err());
        let (skip, extra) = registry.read(&app, |_, ctx| {
            let settings = AgentWorkspaceSettings::as_ref(ctx);
            (
                settings.skip_permissions.value().clone(),
                settings.extra_args.value().clone(),
            )
        });
        assert_eq!(skip, HashMap::from([("claude".to_owned(), false)]));
        assert_eq!(
            extra,
            HashMap::from([("custom:globex-bot".to_owned(), "--tui".to_owned())])
        );

        registry.update(&mut app, |registry, ctx| {
            registry.set_extra_args(&custom, "", ctx).unwrap();
        });
        let extra = registry.read(&app, |_, ctx| {
            AgentWorkspaceSettings::as_ref(ctx)
                .extra_args
                .value()
                .clone()
        });
        assert!(extra.is_empty());
    });
}
