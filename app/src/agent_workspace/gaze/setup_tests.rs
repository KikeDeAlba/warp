use std::path::Path;

use super::*;

fn ok(agent: SetupAgent) -> Result<SetupResult, GazeError> {
    Ok(SetupResult {
        agent: agent.as_arg().to_owned(),
        config_dir: format!("/Users/demo/.warp-oss/accounts/acme/{}", agent.as_arg()),
        changed: vec!["settings.json".to_owned()],
        already_configured: false,
    })
}

#[test]
fn setup_args_follow_the_contract() {
    let args = setup_args(
        SetupAgent::Codex,
        Path::new("/Users/demo/.warp-oss/accounts/acme/codex"),
    );
    assert_eq!(
        args,
        vec![
            "setup",
            "--agent",
            "codex",
            "--config-dir",
            "/Users/demo/.warp-oss/accounts/acme/codex"
        ]
    );
}

#[test]
fn all_successful_setups_are_done() {
    let results = [
        (SetupAgent::Claude, ok(SetupAgent::Claude)),
        (SetupAgent::Codex, ok(SetupAgent::Codex)),
    ];
    assert_eq!(setup_status(&results), SetupStatus::Done);
}

#[test]
fn missing_gaze_wins_over_other_failures() {
    let results = [
        (SetupAgent::Claude, Err(GazeError::Timeout)),
        (SetupAgent::Codex, Err(GazeError::Missing)),
    ];
    assert_eq!(setup_status(&results), SetupStatus::GazeMissing);
}

#[test]
fn failures_name_each_agent() {
    let results = [
        (SetupAgent::Claude, ok(SetupAgent::Claude)),
        (
            SetupAgent::Codex,
            Err(GazeError::Api {
                code: "unsupported_agent".to_owned(),
                message: "codex is not supported".to_owned(),
            }),
        ),
    ];
    assert_eq!(
        setup_status(&results),
        SetupStatus::Failed(
            "codex: gaze error unsupported_agent: codex is not supported".to_owned()
        )
    );
}
