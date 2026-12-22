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
