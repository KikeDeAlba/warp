use std::path::PathBuf;

use super::*;
use crate::agent_workspace::ids::{AccountName, AgentId, BuiltinAgent};

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn spec() -> LaunchSpec {
    LaunchSpec::new(
        AgentId::Builtin(BuiltinAgent::Claude),
        Some(AccountName::new("acme").unwrap()),
    )
}

#[test]
fn launch_spec_carries_selected_brains_and_directory() {
    let launched = launch_spec(
        &spec(),
        Some(&[brain("globex")]),
        Some(PathBuf::from("/Users/demo/initech")),
    );

    assert_eq!(launched.brains, Some(vec![brain("globex")]));
    assert_eq!(launched.cwd, Some(PathBuf::from("/Users/demo/initech")));
    assert_eq!(launched.agent, spec().agent);
    assert_eq!(launched.account, spec().account);
}

#[test]
fn launch_spec_keeps_an_empty_selection_as_no_memory() {
    let launched = launch_spec(&spec(), Some(&[]), None);

    assert_eq!(launched.brains, Some(Vec::new()));
    assert_eq!(launched.cwd, None);
}

#[test]
fn launch_spec_keeps_request_values_when_not_asked() {
    let mut request = spec();
    request.brains = Some(vec![brain("acme")]);
    request.cwd = Some(PathBuf::from("/Users/demo"));

    let launched = launch_spec(&request, None, None);

    assert_eq!(launched, request);
}

#[test]
fn suggestion_navigation_wraps_forward_and_returns_to_the_input_backward() {
    assert_eq!(next_suggestion(None, 0, true), None);
    assert_eq!(next_suggestion(None, 3, true), Some(0));
    assert_eq!(next_suggestion(Some(2), 3, true), Some(0));
    assert_eq!(next_suggestion(None, 3, false), Some(2));
    assert_eq!(next_suggestion(Some(1), 3, false), Some(0));
    assert_eq!(next_suggestion(Some(0), 3, false), None);
    assert_eq!(next_suggestion(Some(7), 3, false), Some(2));
}
