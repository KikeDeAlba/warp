use std::collections::BTreeMap;

use super::*;

fn globex() -> CustomAgent {
    CustomAgent {
        id: "globex-bot".to_owned(),
        name: "Globex Bot".to_owned(),
        command: "globex-bot --tui".to_owned(),
        detect: None,
        env: BTreeMap::new(),
        account_env: BTreeMap::new(),
    }
}

#[test]
fn detection_labels() {
    assert_eq!(
        detection_label(Some(&DetectionState::Found(PathBuf::from(
            "/Users/demo/bin/claude"
        )))),
        "/Users/demo/bin/claude"
    );
    assert_eq!(
        detection_label(Some(&DetectionState::NotFound)),
        "Not found"
    );
    assert_eq!(detection_label(None), "Detecting…");
}

#[test]
fn custom_agent_details_show_command_detection_and_accounts() {
    let mut agent = globex();
    assert_eq!(
        custom_agent_details(&agent, Some(&None), false),
        "globex-bot --tui · globex-bot not found"
    );
    assert_eq!(
        custom_agent_details(&agent, None, true),
        "globex-bot --tui · Detecting…"
    );
    agent
        .account_env
        .insert("GLOBEX_HOME".to_owned(), "{account_dir}/globex".to_owned());
    assert_eq!(
        custom_agent_details(
            &agent,
            Some(&Some(PathBuf::from("/Users/demo/bin/globex-bot"))),
            false
        ),
        "globex-bot --tui · /Users/demo/bin/globex-bot · per account"
    );
}

#[test]
fn skip_permissions_details_name_the_flag_or_its_absence() {
    assert_eq!(
        skip_permissions_details(BuiltinAgent::Claude),
        "Skip permission prompts adds --allow-dangerously-skip-permissions"
    );
    assert_eq!(
        skip_permissions_details(BuiltinAgent::Gemini),
        "gemini has no option to skip permission prompts"
    );
}
