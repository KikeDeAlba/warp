use super::*;

#[test]
fn dropdown_is_disabled_with_ai_off_when_agent_workspace_is_off() {
    assert!(!default_session_mode_dropdown_enabled(false, false));
}

#[test]
fn dropdown_is_enabled_with_ai_off_when_agent_workspace_is_on() {
    assert!(default_session_mode_dropdown_enabled(false, true));
}

#[test]
fn chooser_is_listed_only_with_the_agent_workspace_flag() {
    assert_eq!(
        default_session_mode_options(true, false, false),
        vec![
            DefaultSessionMode::Terminal,
            DefaultSessionMode::Agent,
            DefaultSessionMode::CloudAgent,
        ]
    );
    assert_eq!(
        default_session_mode_options(true, false, true),
        vec![
            DefaultSessionMode::Terminal,
            DefaultSessionMode::Agent,
            DefaultSessionMode::CloudAgent,
            DefaultSessionMode::Chooser,
        ]
    );
}

#[test]
fn ai_modes_are_hidden_with_ai_off_when_agent_workspace_is_on() {
    assert_eq!(
        default_session_mode_options(false, false, true),
        vec![DefaultSessionMode::Terminal, DefaultSessionMode::Chooser]
    );
}

#[test]
fn docker_sandbox_is_listed_only_with_its_flag() {
    assert_eq!(
        default_session_mode_options(false, true, true),
        vec![
            DefaultSessionMode::Terminal,
            DefaultSessionMode::DockerSandbox,
            DefaultSessionMode::Chooser,
        ]
    );
}
