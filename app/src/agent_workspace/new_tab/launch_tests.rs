use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use super::*;
use crate::agent_workspace::ids::{AgentId, BrainName, BuiltinAgent};

fn account(name: &str) -> AccountName {
    AccountName::new(name).expect("valid account name")
}

#[test]
fn launch_spec_builds_template_with_workspace_and_command() {
    let spec = LaunchSpec::new(
        AgentId::Builtin(BuiltinAgent::Claude),
        Some(account("acme")),
    );

    let template = pane_template(
        "claude",
        &spec,
        Some(PathBuf::from("/Users/demo/projects")),
        BTreeMap::new(),
    );

    assert_eq!(
        template,
        PaneTemplateType::PaneTemplate {
            cwd: PathBuf::from("/Users/demo/projects"),
            commands: vec![CommandTemplate {
                exec: "claude".to_owned(),
            }],
            is_focused: Some(true),
            pane_mode: PaneMode::Terminal,
            shell: None,
            workspace: Some(PaneWorkspaceSpec {
                account: Some(account("acme")),
                agent: Some(AgentId::Builtin(BuiltinAgent::Claude)),
                brains: None,
                extra_env: BTreeMap::new(),
            }),
        }
    );
}

#[test]
fn custom_agent_template_carries_extra_env_and_chosen_brains() {
    let spec = LaunchSpec {
        agent: AgentId::Custom("globex-bot".to_owned()),
        account: None,
        brains: Some(vec![BrainName::new("globex").expect("valid brain name")]),
        cwd: None,
    };
    let extra_env = BTreeMap::from([("GLOBEX_MODE".to_owned(), "demo".to_owned())]);

    let template = pane_template("globex-bot --tui", &spec, None, extra_env);

    let PaneTemplateType::PaneTemplate {
        cwd,
        commands,
        workspace,
        ..
    } = template
    else {
        panic!("expected a leaf pane template");
    };
    assert_eq!(cwd, PathBuf::new());
    assert_eq!(
        commands,
        vec![CommandTemplate {
            exec: "globex-bot --tui".to_owned(),
        }]
    );
    assert_eq!(
        workspace,
        Some(PaneWorkspaceSpec {
            account: None,
            agent: Some(AgentId::Custom("globex-bot".to_owned())),
            brains: Some(vec![BrainName::new("globex").expect("valid brain name")]),
            extra_env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "demo".to_owned())]),
        })
    );
}

#[test]
fn tab_title_includes_the_account_when_present() {
    assert_eq!(
        tab_title("Claude Code", Some(&account("acme"))),
        "Claude Code — acme"
    );
    assert_eq!(tab_title("Claude Code", None), "Claude Code");
}

#[test]
fn chosen_directory_overrides_the_startup_directory() {
    let spec = LaunchSpec {
        cwd: Some(PathBuf::from("/Users/demo/acme")),
        ..LaunchSpec::new(AgentId::Builtin(BuiltinAgent::Codex), None)
    };

    let template = pane_template(
        "codex",
        &spec,
        Some(PathBuf::from("/Users/demo")),
        BTreeMap::new(),
    );

    let PaneTemplateType::PaneTemplate { cwd, .. } = template else {
        panic!("expected a leaf pane template");
    };
    assert_eq!(cwd, PathBuf::from("/Users/demo/acme"));
}

#[test]
fn builtin_agents_skip_permissions_by_default() {
    let args = launch_args(
        &AgentId::Builtin(BuiltinAgent::Claude),
        &HashMap::new(),
        &HashMap::new(),
    )
    .unwrap();

    assert_eq!(
        args,
        vec!["--allow-dangerously-skip-permissions".to_owned()]
    );
}

#[test]
fn skip_permissions_can_be_turned_off_per_agent() {
    let skip = HashMap::from([("codex".to_owned(), false)]);

    assert!(
        launch_args(
            &AgentId::Builtin(BuiltinAgent::Codex),
            &skip,
            &HashMap::new()
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        launch_args(
            &AgentId::Builtin(BuiltinAgent::OpenCode),
            &skip,
            &HashMap::new()
        )
        .unwrap(),
        vec!["--auto".to_owned()]
    );
}

#[test]
fn agents_without_a_skip_flag_get_none() {
    assert!(
        launch_args(
            &AgentId::Builtin(BuiltinAgent::Gemini),
            &HashMap::new(),
            &HashMap::new()
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        launch_args(
            &AgentId::Custom("globex-bot".to_owned()),
            &HashMap::new(),
            &HashMap::new()
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn extra_args_are_split_like_a_shell_and_follow_the_skip_flag() {
    let extra = HashMap::from([
        (
            "claude".to_owned(),
            "--model opus --add-dir '/Users/demo/Acme Docs'".to_owned(),
        ),
        ("custom:globex-bot".to_owned(), "--tui".to_owned()),
    ]);

    assert_eq!(
        launch_args(
            &AgentId::Builtin(BuiltinAgent::Claude),
            &HashMap::new(),
            &extra
        )
        .unwrap(),
        vec![
            "--allow-dangerously-skip-permissions".to_owned(),
            "--model".to_owned(),
            "opus".to_owned(),
            "--add-dir".to_owned(),
            "/Users/demo/Acme Docs".to_owned(),
        ]
    );
    assert_eq!(
        launch_args(
            &AgentId::Custom("globex-bot".to_owned()),
            &HashMap::new(),
            &extra
        )
        .unwrap(),
        vec!["--tui".to_owned()]
    );
}

#[test]
fn unparsable_extra_args_block_the_launch() {
    let extra = HashMap::from([("cursor".to_owned(), "--model 'unterminated".to_owned())]);

    let error = launch_args(
        &AgentId::Builtin(BuiltinAgent::Cursor),
        &HashMap::new(),
        &extra,
    )
    .unwrap_err();
    assert!(error.contains("cursor"), "{error}");
    assert!(error.contains("extra arguments"), "{error}");
}

#[test]
fn command_line_quotes_each_argument() {
    assert_eq!(command_line("claude", &[]), "claude");
    assert_eq!(
        command_line(
            "globex-bot --tui",
            &[
                "--name".to_owned(),
                "Acme Corp".to_owned(),
                "$HOME;rm".to_owned()
            ]
        ),
        "globex-bot --tui --name 'Acme Corp' '$HOME;rm'"
    );
}

#[test]
fn every_builtin_harness_gets_its_own_default_argv() {
    let expected = [
        (
            BuiltinAgent::Claude,
            vec!["--allow-dangerously-skip-permissions"],
        ),
        (
            BuiltinAgent::Codex,
            vec!["--dangerously-bypass-approvals-and-sandbox"],
        ),
        (BuiltinAgent::OpenCode, vec!["--auto"]),
        (BuiltinAgent::Cursor, vec!["--force"]),
        (
            BuiltinAgent::Antigravity,
            vec!["--dangerously-skip-permissions"],
        ),
        (BuiltinAgent::Gemini, vec![]),
    ];
    for (agent, flags) in expected {
        assert_eq!(
            launch_args(&AgentId::Builtin(agent), &HashMap::new(), &HashMap::new()).unwrap(),
            flags,
            "{agent:?}"
        );
    }
}

#[test]
fn turning_skip_permissions_off_keeps_only_the_extra_args_for_each_harness() {
    for agent in enum_iterator::all::<BuiltinAgent>() {
        let id = AgentId::Builtin(agent);
        let skip = HashMap::from([(id.to_string(), false)]);
        let extra = HashMap::from([(id.to_string(), "--profile acme".to_owned())]);

        assert_eq!(
            launch_args(&id, &skip, &extra).unwrap(),
            vec!["--profile".to_owned(), "acme".to_owned()],
            "{agent:?}"
        );
    }
}

#[test]
fn extra_args_for_one_harness_never_leak_into_another() {
    let extra = HashMap::from([("codex".to_owned(), "--model gpt-acme".to_owned())]);

    assert_eq!(
        launch_args(
            &AgentId::Builtin(BuiltinAgent::Claude),
            &HashMap::new(),
            &extra
        )
        .unwrap(),
        vec!["--allow-dangerously-skip-permissions".to_owned()]
    );
}

#[test]
fn hostile_extra_args_stay_one_quoted_word_each_on_the_command_line() {
    let extra = HashMap::from([(
        "claude".to_owned(),
        r#"--append-system-prompt "Acme; rm -rf / $(whoami) `id` 'x'""#.to_owned(),
    )]);
    let args = launch_args(
        &AgentId::Builtin(BuiltinAgent::Claude),
        &HashMap::new(),
        &extra,
    )
    .unwrap();

    assert_eq!(args.len(), 3);
    assert_eq!(args[2], "Acme; rm -rf / $(whoami) `id` 'x'");
    let line = command_line("claude", &args);
    assert_eq!(shell_words::split(&line).unwrap()[1..], args[..]);
}
