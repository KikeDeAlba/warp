use std::collections::BTreeMap;

use uuid::Uuid;
use warp_core::features::FeatureFlag;
use warpui::App;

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
        extra_env: BTreeMap::new(),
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

#[test]
fn extra_env_round_trips_through_the_snapshot() {
    let binding = PaneBinding {
        account: None,
        agent: Some(AgentId::Custom("globex-bot".to_owned())),
        brains: Vec::new(),
        extra_env: BTreeMap::from([("GLOBEX_MODE".to_owned(), "fast".to_owned())]),
    };
    let json = PaneWorkspaceSnapshot::from_binding(&binding)
        .to_json()
        .unwrap();
    assert!(json.contains(r#""extra_env":{"GLOBEX_MODE":"fast"}"#));
    assert_eq!(
        restored_binding(Some(&json), SessionFileRead::Missing),
        binding
    );
}

#[test]
fn flag_off_keeps_the_restored_snapshot_instead_of_null() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(false);
    App::test((), |mut app| async move {
        let pane = Uuid::from_u128(42);
        let stored = r#"{"version":1,"account":"acme","brains":["acme"]}"#;
        app.update(|ctx| {
            restore_pane_binding(pane.as_bytes(), Some(stored), ctx);
            assert_eq!(
                pane_snapshot_json(pane.as_bytes(), ctx),
                Some(stored.to_owned())
            );
            assert_eq!(
                pane_snapshot_json(Uuid::from_u128(43).as_bytes(), ctx),
                None
            );
            on_pane_closed(pane.as_bytes(), ctx);
            assert_eq!(pane_snapshot_json(pane.as_bytes(), ctx), None);
        });
    });
}

#[test]
fn live_binding_wins_over_the_restored_snapshot() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let workspace = app.add_singleton_model(|_| AgentWorkspaceModel::new());
        let pane = Uuid::from_u128(44);
        preserve_restored_snapshot(pane.as_bytes(), Some(r#"{"version":1,"brains":["old"]}"#));
        app.read(|ctx| {
            assert_eq!(
                pane_snapshot_json(pane.as_bytes(), ctx),
                Some(r#"{"version":1,"brains":["old"]}"#.to_owned())
            );
        });
        workspace.update(&mut app, |model, ctx| {
            model.bind(
                SessionId(pane),
                PaneBinding {
                    brains: vec![brain("acme")],
                    ..Default::default()
                },
                ctx,
            );
        });
        app.read(|ctx| {
            assert_eq!(
                pane_snapshot_json(pane.as_bytes(), ctx),
                Some(r#"{"version":1,"account":null,"agent":null,"brains":["acme"]}"#.to_owned())
            );
        });
    });
}
