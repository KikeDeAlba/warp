use super::*;
use crate::agent_workspace::ids::BuiltinAgent;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn toggle_appends_and_removes() {
    let loaded = vec![brain("acme")];

    let with_globex = toggle(&loaded, &brain("globex"));
    let without_acme = toggle(&with_globex, &brain("acme"));

    assert_eq!(with_globex, vec![brain("acme"), brain("globex")]);
    assert_eq!(without_acme, vec![brain("globex")]);
}

#[test]
fn toggling_the_last_brain_leaves_no_brains() {
    assert_eq!(
        toggle(&[brain("acme")], &brain("acme")),
        Vec::<BrainName>::new()
    );
}

#[test]
fn rename_replaces_in_place() {
    let change = BrainChange::Renamed {
        from: brain("globex"),
        to: brain("globex2"),
    };

    assert_eq!(
        change.apply(&[brain("acme"), brain("globex"), brain("initech")]),
        vec![brain("acme"), brain("globex2"), brain("initech")]
    );
}

#[test]
fn merge_replaces_with_target_and_dedupes() {
    let change = BrainChange::Merged {
        from: brain("globex"),
        into: brain("acme"),
    };

    assert_eq!(
        change.apply(&[brain("globex"), brain("initech"), brain("acme")]),
        vec![brain("acme"), brain("initech")]
    );
}

#[test]
fn removal_drops_the_brain() {
    let change = BrainChange::Removed(brain("acme"));

    assert_eq!(
        change.apply(&[brain("acme"), brain("globex")]),
        vec![brain("globex")]
    );
}

#[test]
fn snapshot_json_round_trip() {
    let snapshot = PaneWorkspaceSnapshot {
        version: PANE_SNAPSHOT_VERSION,
        account: Some(AccountName::new("acme").unwrap()),
        agent: Some(AgentId::Custom("globex-bot".to_owned())),
        brains: vec![brain("acme"), brain("globex")],
    };

    let json = snapshot.to_json().unwrap();

    assert_eq!(
        json,
        r#"{"version":1,"account":"acme","agent":"custom:globex-bot","brains":["acme","globex"]}"#
    );
    assert_eq!(PaneWorkspaceSnapshot::parse(&json), Some(snapshot));
}

#[test]
fn snapshot_with_unknown_version_is_ignored() {
    assert_eq!(
        PaneWorkspaceSnapshot::parse(r#"{"version":2,"brains":["acme"]}"#),
        None
    );
}

#[test]
fn restore_prefers_valid_file_over_snapshot() {
    let stored = r#"{"version":1,"account":"acme","agent":"claude","brains":["acme"]}"#;

    let binding = restored_binding(Some(stored), SessionFileRead::Valid(vec![brain("globex")]));

    assert_eq!(binding.brains, vec![brain("globex")]);
    assert_eq!(binding.account, Some(AccountName::new("acme").unwrap()));
    assert_eq!(binding.agent, Some(AgentId::Builtin(BuiltinAgent::Claude)));
}

#[test]
fn restore_uses_snapshot_brains_when_file_is_missing() {
    let stored = r#"{"version":1,"brains":["acme"]}"#;

    let binding = restored_binding(Some(stored), SessionFileRead::Missing);

    assert_eq!(binding.brains, vec![brain("acme")]);
}

#[test]
fn restore_with_invalid_file_or_snapshot_has_no_brains() {
    let stored = r#"{"version":1,"brains":["acme"]}"#;

    assert_eq!(
        restored_binding(Some(stored), SessionFileRead::Invalid).brains,
        Vec::<BrainName>::new()
    );
    assert_eq!(
        restored_binding(Some("not json"), SessionFileRead::Missing),
        PaneBinding::default()
    );
}
