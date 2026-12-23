use std::path::PathBuf;

use super::*;
use crate::agent_workspace::gaze::setup::SetupAgent;

fn acme(setup: SetupStatus) -> Account {
    Account {
        name: AccountName::new("acme").unwrap(),
        dir: PathBuf::from("/Users/demo/.warp-oss/accounts/acme"),
        has_claude: true,
        has_codex: false,
        setup,
    }
}

#[test]
fn details_show_dirs_tabs_and_setup() {
    assert_eq!(
        account_details(&acme(SetupStatus::Done), 0),
        "claude: yes · codex: missing · no open tabs · gaze setup: done"
    );
    assert_eq!(
        account_details(&acme(SetupStatus::GazeMissing), 2),
        "claude: yes · codex: missing · 2 open tabs · gaze setup: gaze not found"
    );
    assert!(account_details(&acme(SetupStatus::Running), 1).contains("1 open tab ·"));
}

#[test]
fn failed_setup_shows_reason() {
    assert_eq!(
        setup_label(&SetupStatus::Failed(
            "codex: gaze did not answer in time".to_owned()
        )),
        "gaze setup failed: codex: gaze did not answer in time"
    );
}

#[test]
fn import_message_names_the_target() {
    let name = AccountName::new("globex").unwrap();
    assert_eq!(
        import_message(&name, ImportKind::Account),
        "Folder imported as account globex"
    );
    assert_eq!(
        import_message(&name, ImportKind::Agent(SetupAgent::Claude)),
        "Folder imported as the claude folder of account globex"
    );
}

#[test]
fn login_spec_opens_the_agent_with_the_account_and_default_brains() {
    use crate::agent_workspace::new_tab::launch::pane_template;
    use crate::launch_configs::launch_config::PaneTemplateType;

    let account = AccountName::new("acme").unwrap();
    for agent in [BuiltinAgent::Claude, BuiltinAgent::Codex] {
        let spec = login_spec(agent, &account);
        assert_eq!(spec.agent, AgentId::Builtin(agent));
        assert_eq!(spec.account.as_ref(), Some(&account));
        assert_eq!(spec.brains, None);

        let PaneTemplateType::PaneTemplate {
            commands,
            workspace,
            ..
        } = pane_template(agent.executable(), &spec, None, Default::default())
        else {
            panic!("expected a pane template");
        };
        assert_eq!(commands[0].exec, agent.executable());
        let workspace = workspace.expect("workspace spec");
        assert_eq!(workspace.account, Some(account.clone()));
        assert_eq!(workspace.agent, Some(AgentId::Builtin(agent)));
    }
}

#[test]
fn delete_warning_names_global_links_into_the_account() {
    assert_eq!(delete_link_warning(&[]), None);
    assert_eq!(
        delete_link_warning(&[".claude"]).as_deref(),
        Some(
            "~/.claude is a symlink into this account. Moving it to trash leaves ~/.claude broken."
        )
    );
    assert_eq!(
        delete_link_warning(&[".claude", ".codex"]).as_deref(),
        Some(
            "~/.claude and ~/.codex are symlinks into this account. Moving it to trash leaves them broken."
        )
    );
}
