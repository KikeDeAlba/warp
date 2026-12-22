use std::collections::BTreeMap;

use uuid::Uuid;
use warpui::{App, ModelHandle};

use super::*;
use crate::agent_workspace::ids::SessionId;
use crate::agent_workspace::session::PaneBinding;
use crate::test_util::settings::initialize_settings_for_tests;

fn account(name: &str) -> AccountName {
    AccountName::new(name).unwrap()
}

fn setup(app: &mut App, paths: &WorkspacePaths) -> ModelHandle<AccountStore> {
    initialize_settings_for_tests(app);
    app.add_singleton_model(|_| AgentWorkspaceModel::new());
    let paths = paths.clone();
    app.add_singleton_model(move |_| AccountStore::with_paths(Some(paths)))
}

fn workspace() -> (tempfile::TempDir, WorkspacePaths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = WorkspacePaths::new(dir.path().join(".warp-oss"));
    (dir, paths)
}

fn names(store: &ModelHandle<AccountStore>, app: &App) -> Vec<String> {
    store.read(app, |store, _| {
        store
            .accounts()
            .iter()
            .map(|a| a.name.to_string())
            .collect()
    })
}

#[test]
fn create_lists_account_and_marks_gaze_missing_without_client() {
    App::test((), |mut app| async move {
        let (_dir, paths) = workspace();
        let store = setup(&mut app, &paths);

        let created = store
            .update(&mut app, |store, ctx| store.create("acme", ctx))
            .unwrap();

        assert_eq!(created, account("acme"));
        assert_eq!(names(&store, &app), vec!["acme"]);
        store.read(&app, |store, _| {
            let acme = store.get(&account("acme")).unwrap();
            assert!(acme.has_claude && acme.has_codex);
            assert_eq!(acme.setup, SetupStatus::GazeMissing);
        });
    });
}

#[test]
fn invalid_names_are_rejected() {
    App::test((), |mut app| async move {
        let (_dir, paths) = workspace();
        let store = setup(&mut app, &paths);
        for name in ["", "Acme", "../acme", ".trash", "a/b"] {
            let result = store.update(&mut app, |store, ctx| store.create(name, ctx));
            assert!(
                matches!(result, Err(AccountError::InvalidName(_))),
                "{name}"
            );
        }
    });
}

#[test]
fn rename_refused_while_bound() {
    App::test((), |mut app| async move {
        let (_dir, paths) = workspace();
        let store = setup(&mut app, &paths);
        store
            .update(&mut app, |store, ctx| store.create("acme", ctx))
            .unwrap();
        AgentWorkspaceModel::handle(&app).update(&mut app, |model, ctx| {
            model.bind(
                SessionId(Uuid::from_u128(1)),
                PaneBinding {
                    account: Some(account("acme")),
                    agent: None,
                    brains: Vec::new(),
                    extra_env: BTreeMap::new(),
                },
                ctx,
            );
        });

        let renamed = store.update(&mut app, |store, ctx| {
            store.rename(&account("acme"), "globex", ctx)
        });
        let trashed = store.update(&mut app, |store, ctx| store.trash(&account("acme"), ctx));

        assert!(matches!(renamed, Err(AccountError::InUse { count: 1, .. })));
        assert!(matches!(trashed, Err(AccountError::InUse { count: 1, .. })));
        assert_eq!(names(&store, &app), vec!["acme"]);
    });
}

#[test]
fn rename_and_trash_keep_the_default_account_consistent() {
    App::test((), |mut app| async move {
        let (_dir, paths) = workspace();
        let store = setup(&mut app, &paths);
        store.update(&mut app, |store, ctx| {
            store.create("acme", ctx).unwrap();
            store.set_default_account(Some(account("acme")), ctx);
        });

        store
            .update(&mut app, |store, ctx| {
                store.rename(&account("acme"), "acme-old", ctx)
            })
            .unwrap();
        let default_after_rename = store.read(&app, |store, ctx| store.default_account(ctx));
        let trashed = store
            .update(&mut app, |store, ctx| {
                store.trash(&account("acme-old"), ctx)
            })
            .unwrap();
        let default_after_trash = store.read(&app, |store, ctx| store.default_account(ctx));

        assert_eq!(default_after_rename, Some(account("acme-old")));
        assert_eq!(default_after_trash, None);
        assert!(trashed.starts_with(paths.accounts_trash_dir()));
        assert!(names(&store, &app).is_empty());
    });
}

#[test]
fn reload_picks_up_folders_created_outside_warp() {
    App::test((), |mut app| async move {
        let (_dir, paths) = workspace();
        let store = setup(&mut app, &paths);
        fs::create_account(&paths, &account("globex")).unwrap();

        store.update(&mut app, |store, ctx| store.ensure_loaded(ctx));

        assert_eq!(names(&store, &app), vec!["globex"]);
        store.read(&app, |store, _| {
            assert_eq!(
                store.get(&account("globex")).unwrap().setup,
                SetupStatus::Unknown
            );
        });
    });
}

async fn next_import(
    receiver: &async_channel::Receiver<AccountStoreEvent>,
) -> (AccountName, Result<ImportKind, String>) {
    loop {
        if let AccountStoreEvent::ImportFinished { name, result } = receiver.recv().await.unwrap() {
            return (name, result);
        }
    }
}

#[test]
fn import_runs_in_the_background_and_reports_the_outcome() {
    App::test((), |mut app| async move {
        let (dir, paths) = workspace();
        let store = setup(&mut app, &paths);
        let (sender, receiver) = async_channel::unbounded();
        app.update(|ctx| {
            ctx.subscribe_to_model(&store, move |_, event, _| {
                let _ = sender.try_send(event.clone());
            });
        });
        let source = dir.path().join("codex-acme");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("auth.json"), "{}").unwrap();

        let name = store
            .update(&mut app, |store, ctx| store.import(&source, "acme", ctx))
            .unwrap();
        assert_eq!(name, account("acme"));
        assert_eq!(
            next_import(&receiver).await,
            (account("acme"), Ok(ImportKind::Agent(SetupAgent::Codex)))
        );
        assert_eq!(names(&store, &app), vec!["acme"]);
        assert!(!source.exists());

        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        store
            .update(&mut app, |store, ctx| store.import(&empty, "globex", ctx))
            .unwrap();
        let (_, result) = next_import(&receiver).await;
        assert!(result.unwrap_err().contains("not an account"));
        assert_eq!(names(&store, &app), vec!["acme"]);
    });
}
