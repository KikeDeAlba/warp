use std::collections::BTreeMap;
use std::path::Path;

use uuid::Uuid;
use warp_core::features::FeatureFlag;
use warpui::{App, ModelHandle};

use super::session_file::{SessionFileRead, read, session_file_path};
use super::*;
use crate::agent_workspace::session::PaneBinding;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn session(n: u128) -> SessionId {
    SessionId(Uuid::from_u128(n))
}

fn binding(brains: &[&str]) -> PaneBinding {
    PaneBinding {
        account: None,
        agent: None,
        brains: brains.iter().map(|name| brain(name)).collect(),
        extra_env: BTreeMap::new(),
    }
}

fn setup(
    app: &mut App,
    dir: &Path,
) -> (ModelHandle<AgentWorkspaceModel>, ModelHandle<BrainsModel>) {
    let workspace = app.add_singleton_model(|_| AgentWorkspaceModel::new());
    let brains = app.add_singleton_model(|_| BrainsModel::new());
    let dir = dir.to_path_buf();
    brains.update(app, |model, ctx| model.start_in(Some(dir), ctx));
    (workspace, brains)
}

fn file_brains(
    app: &App,
    brains: &ModelHandle<BrainsModel>,
    dir: &Path,
    id: SessionId,
) -> SessionFileRead {
    brains.read(app, |model, _| model.flush_session_files());
    read(&session_file_path(dir, id))
}

#[test]
fn binding_a_pane_writes_its_brains_file() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());

        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });

        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Valid(vec![brain("acme")])
        );
    });
}

#[test]
fn unloading_last_brain_writes_empty_list() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });

        app.update(|ctx| toggle_brain(session(1), &brain("acme"), ctx));

        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Valid(Vec::new())
        );
    });
}

#[test]
fn unload_all_writes_empty_list() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme", "globex"]), ctx);
        });

        app.update(|ctx| unload_all(session(1), ctx));

        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Valid(Vec::new())
        );
    });
}

#[test]
fn closing_a_pane_deletes_its_brains_file() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });

        app.update(|ctx| lifecycle::on_pane_closed(session(1).0.as_bytes(), ctx));

        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Missing
        );
    });
}

#[test]
fn rename_merge_rm_rewrite_bindings() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme", "globex"]), ctx);
            model.bind(session(2), binding(&["globex"]), ctx);
            model.bind(session(3), binding(&["initech"]), ctx);
        });

        app.update(|ctx| {
            apply_brain_change(
                &BrainChange::Renamed {
                    from: brain("globex"),
                    to: brain("globex2"),
                },
                ctx,
            );
            apply_brain_change(
                &BrainChange::Merged {
                    from: brain("globex2"),
                    into: brain("acme"),
                },
                ctx,
            );
            apply_brain_change(&BrainChange::Removed(brain("initech")), ctx);
        });

        let bound = workspace.read(&app, |model, _| {
            [session(1), session(2), session(3)].map(|id| model.binding(id).unwrap().brains.clone())
        });
        assert_eq!(
            bound,
            [vec![brain("acme")], vec![brain("acme")], Vec::new()]
        );
        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(2)),
            SessionFileRead::Valid(vec![brain("acme")])
        );
    });
}
