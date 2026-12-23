use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use warp_core::features::FeatureFlag;
use warpui::{App, ModelHandle};

use super::session_file::{SessionFileRead, read, session_file_path};
use super::*;
use crate::agent_workspace::gaze::GazeClient;
use crate::agent_workspace::session::PaneBinding;
use crate::agent_workspace::settings::AgentWorkspaceSettings;
use crate::test_util::settings::initialize_settings_for_tests;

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
fn gaze_error_codes_match_regardless_of_case() {
    assert!(is_error_code("NOT_EMPTY", error_codes::NOT_EMPTY));
    assert!(is_error_code("not_found", error_codes::NOT_FOUND));
    assert!(is_error_code("Not_Found", error_codes::NOT_FOUND));
    assert!(!is_error_code("conflict", error_codes::NOT_FOUND));
}

#[test]
fn set_pane_brains_replaces_the_loaded_brains() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });

        app.update(|ctx| set_pane_brains(session(1), &[brain("globex"), brain("initech")], ctx));

        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Valid(vec![brain("globex"), brain("initech")])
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

const FAKE_GAZE: &str = r#"#!/bin/sh
echo "$@" >> "$GAZE_FAKE_LOG"
ts='"createdAt":"2026-01-10T09:00:00Z","updatedAt":"2026-01-10T09:00:00Z"'
case "$1 $2" in
  "brain ls") printf '{"ok":true,"command":"brain ls","schemaVersion":1,"data":[{"name":"acme","title":"Acme","notes":3,"rules":0,"pending":1,%s}]}' "$ts";;
  "brain create") printf '{"ok":true,"command":"brain create","schemaVersion":1,"data":{"name":"%s","title":"%s",%s}}' "$3" "$3" "$ts";;
  "brain rename")
    if [ "$4" = "taken" ]; then
      printf '{"ok":false,"command":"brain rename","schemaVersion":1,"error":{"code":"already_exists","message":"brain taken already exists"}}'; exit 1
    fi
    printf '{"ok":true,"command":"brain rename","schemaVersion":1,"data":{"from":"%s","brain":{"name":"%s",%s}}}' "$3" "$4" "$ts";;
  "brain merge") printf '{"ok":true,"command":"brain merge","schemaVersion":1,"data":{"from":"%s","into":"%s","movedNotes":2,"movedRules":0,"brain":{"name":"%s",%s}}}' "$3" "$4" "$4" "$ts";;
  "brain rm")
    if [ "$3" = "initech" ] && [ "$4" != "--force" ]; then
      printf '{"ok":false,"command":"brain rm","schemaVersion":1,"error":{"code":"NOT_EMPTY","message":"brain has 12 notes; use --force"}}'; exit 1
    fi
    printf '{"ok":true,"command":"brain rm","schemaVersion":1,"data":{"name":"%s","removedNotes":0,"removedRules":0}}' "$3";;
  "pending ls") printf '{"ok":true,"command":"pending ls","schemaVersion":1,"data":[{"id":"p_7k2m9x","kind":"decision","title":"Use tmp and rename","suggestedBrains":["acme"]}]}';;
  "pending assign") printf '{"ok":true,"command":"pending assign","schemaVersion":1,"data":{"id":"%s","brain":"%s","noteId":"n_demo0001"}}' "$3" "$4";;
  "pending discard") printf '{"ok":true,"command":"pending discard","schemaVersion":1,"data":{"id":"%s"}}' "$3";;
  *) printf '{"ok":false,"command":"x","schemaVersion":1,"error":{"code":"internal","message":"unexpected"}}'; exit 1;;
esac
"#;

struct FakeGaze {
    _dir: tempfile::TempDir,
    log: PathBuf,
    sessions: PathBuf,
}

impl FakeGaze {
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                !line.starts_with("brain ls")
                    && !line.starts_with("pending ls")
                    && !line.starts_with("status")
            })
            .map(str::to_owned)
            .collect()
    }
}

fn setup_with_fake_gaze(
    app: &mut App,
) -> (
    FakeGaze,
    ModelHandle<AgentWorkspaceModel>,
    ModelHandle<BrainsModel>,
    async_channel::Receiver<BrainsModelEvent>,
) {
    use std::os::unix::fs::PermissionsExt as _;

    initialize_settings_for_tests(app);
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("gaze");
    std::fs::write(&script, FAKE_GAZE).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.path().join("calls.log");
    std::fs::write(&log, "").unwrap();
    let sessions = dir.path().join("brain_sessions");
    // SAFETY: nextest runs every test in its own process, so nothing reads the environment
    // concurrently while it is set here.
    unsafe { std::env::set_var("GAZE_FAKE_LOG", &log) };

    app.update(|ctx| {
        use settings::Setting as _;
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            let _ = settings
                .gaze_path
                .set_value(script.to_string_lossy().into_owned(), ctx);
        });
    });
    app.add_singleton_model(|_| GazeClient::new());
    let (workspace, brains) = setup(app, &sessions);
    let (sender, receiver) = async_channel::unbounded();
    app.update(|ctx| {
        ctx.subscribe_to_model(&brains, move |_, event, _| {
            let _ = sender.try_send(event.clone());
        });
    });
    (
        FakeGaze {
            _dir: dir,
            log,
            sessions,
        },
        workspace,
        brains,
        receiver,
    )
}

async fn next_outcome(receiver: &async_channel::Receiver<BrainsModelEvent>) -> BrainsModelEvent {
    loop {
        match receiver.recv().await.unwrap() {
            BrainsModelEvent::Changed => continue,
            outcome => return outcome,
        }
    }
}

fn brains_of(
    app: &App,
    workspace: &ModelHandle<AgentWorkspaceModel>,
    id: SessionId,
) -> Vec<BrainName> {
    workspace.read(app, |model, _| model.binding(id).unwrap().brains.clone())
}

#[test]
fn brain_page_operations_run_the_gaze_commands_and_rewrite_open_bindings() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let (gaze, workspace, brains, events) = setup_with_fake_gaze(&mut app);
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme", "globex"]), ctx);
            model.bind(session(2), binding(&["globex"]), ctx);
            model.bind(session(3), binding(&["initech"]), ctx);
        });

        brains.update(&mut app, |model, ctx| {
            model.create_brain(brain("hooli"), Some("Hooli".to_owned()), ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded("Created brain hooli".to_owned())
        );

        brains.update(&mut app, |model, ctx| {
            model.rename_brain(brain("globex"), brain("globex2"), false, ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded("Renamed globex to globex2".to_owned())
        );
        assert_eq!(
            brains_of(&app, &workspace, session(1)),
            vec![brain("acme"), brain("globex2")]
        );
        assert_eq!(
            brains_of(&app, &workspace, session(2)),
            vec![brain("globex2")]
        );

        brains.update(&mut app, |model, ctx| {
            model.merge_brain(brain("globex2"), brain("acme"), true, ctx)
        });
        assert!(matches!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded(message) if message.starts_with("Merged globex2 into acme")
        ));
        assert_eq!(brains_of(&app, &workspace, session(1)), vec![brain("acme")]);
        assert_eq!(brains_of(&app, &workspace, session(2)), vec![brain("acme")]);

        brains.update(&mut app, |model, ctx| {
            model.remove_brain(brain("initech"), false, ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::RemovalNeedsForce(brain("initech"))
        );
        assert_eq!(
            brains_of(&app, &workspace, session(3)),
            vec![brain("initech")]
        );

        brains.update(&mut app, |model, ctx| {
            model.remove_brain(brain("initech"), true, ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded("Deleted brain initech".to_owned())
        );
        assert_eq!(
            brains_of(&app, &workspace, session(3)),
            Vec::<BrainName>::new()
        );

        brains.update(&mut app, |model, ctx| {
            model.assign_pending("p_7k2m9x".to_owned(), brain("acme"), ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded("Assigned the note to acme".to_owned())
        );
        brains.update(&mut app, |model, ctx| {
            model.discard_pending("p_7k2m9x".to_owned(), ctx)
        });
        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationSucceeded("Discarded the note".to_owned())
        );

        assert_eq!(
            gaze.calls(),
            vec![
                "brain create hooli --title Hooli --json",
                "brain rename globex globex2 --json",
                "brain merge globex2 acme --share --json",
                "brain rm initech --json",
                "brain rm initech --force --json",
                "pending assign p_7k2m9x acme --json",
                "pending discard p_7k2m9x --json",
            ]
        );
        assert_eq!(
            file_brains(&app, &brains, &gaze.sessions, session(2)),
            SessionFileRead::Valid(vec![brain("acme")])
        );
        assert_eq!(
            file_brains(&app, &brains, &gaze.sessions, session(3)),
            SessionFileRead::Valid(Vec::new())
        );
    });
}

#[test]
fn failed_gaze_operation_leaves_open_bindings_untouched() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let (gaze, workspace, brains, events) = setup_with_fake_gaze(&mut app);
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });

        brains.update(&mut app, |model, ctx| {
            model.rename_brain(brain("acme"), brain("taken"), false, ctx)
        });

        assert_eq!(
            next_outcome(&events).await,
            BrainsModelEvent::OperationFailed("brain taken already exists".to_owned())
        );
        assert_eq!(brains_of(&app, &workspace, session(1)), vec![brain("acme")]);
        assert_eq!(gaze.calls(), vec!["brain rename acme taken --json"]);
    });
}

#[test]
fn unreadable_brains_file_is_left_untouched_until_the_user_picks_brains() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        let path = session_file_path(dir.path(), session(1));
        let future = r#"{"version":2,"brains":["acme"],"updated_at":"2030-01-01T00:00:00Z"}"#;
        std::fs::write(&path, future).unwrap();

        brains.update(&mut app, |model, _| model.protect_session_file(session(1)));
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&[]), ctx);
        });
        brains.read(&app, |model, _| model.flush_session_files());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), future);
        app.read(|ctx| {
            assert_eq!(
                tab_indicator(Some(session(1)), ctx).as_deref(),
                Some(tab_menu::UNREADABLE_BRAINS_FILE_LABEL)
            );
        });

        app.update(|ctx| toggle_brain(session(1), &brain("acme"), ctx));
        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Valid(vec![brain("acme")])
        );
        app.read(|ctx| {
            assert_eq!(
                tab_indicator(Some(session(1)), ctx).as_deref(),
                Some("acme")
            )
        });
    });
}

#[test]
fn closing_a_pane_with_an_unreadable_brains_file_keeps_it() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        let path = session_file_path(dir.path(), session(1));
        std::fs::write(&path, "not json").unwrap();
        brains.update(&mut app, |model, _| model.protect_session_file(session(1)));
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&[]), ctx);
        });

        app.update(|ctx| lifecycle::on_pane_closed(session(1).0.as_bytes(), ctx));

        brains.read(&app, |model, _| model.flush_session_files());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
        brains.read(&app, |model, _| {
            assert!(!model.is_session_file_protected(session(1)))
        });
    });
}

#[test]
fn changing_brains_of_a_closed_pane_does_not_recreate_it() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        let dir = tempfile::tempdir().unwrap();
        let (workspace, brains) = setup(&mut app, dir.path());
        workspace.update(&mut app, |model, ctx| {
            model.bind(session(1), binding(&["acme"]), ctx);
        });
        app.update(|ctx| lifecycle::on_pane_closed(session(1).0.as_bytes(), ctx));

        app.update(|ctx| toggle_brain(session(1), &brain("globex"), ctx));
        app.update(|ctx| unload_all(session(1), ctx));

        workspace.read(&app, |model, _| {
            assert!(model.binding(session(1)).is_none())
        });
        assert_eq!(
            file_brains(&app, &brains, dir.path(), session(1)),
            SessionFileRead::Missing
        );
    });
}
