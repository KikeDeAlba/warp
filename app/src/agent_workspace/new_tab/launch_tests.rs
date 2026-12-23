use std::collections::BTreeMap;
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
