use std::fs;
use std::time::Duration;

use futures::future::{Either, select};
use warpui::App;
use warpui::r#async::Timer;

use super::*;
use crate::agent_workspace::fs_util::write_atomic;

const WAIT: Duration = Duration::from_secs(10);

struct Probe {
    _watcher: Option<ModelHandle<BulkFilesystemWatcher>>,
}

impl Entity for Probe {
    type Event = ();
}

async fn changed(receiver: &async_channel::Receiver<()>) -> bool {
    let event = Box::pin(receiver.recv());
    let timeout = Box::pin(Timer::after(WAIT));
    let outcome = match select(event, timeout).await {
        Either::Left((result, _)) => result.is_ok(),
        Either::Right(_) => false,
    };
    while receiver.try_recv().is_ok() {}
    outcome
}

async fn settle() {
    Timer::after(Duration::from_millis(700)).await;
}

#[test]
fn file_watch_reports_writes_replacements_and_removals() {
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("rules").join("RULES.md");
        let (sender, receiver) = async_channel::unbounded();
        let _probe = app.add_model(|ctx| Probe {
            _watcher: watch_file_parent(&file, ctx, move |_, _| {
                let _ = sender.try_send(());
            }),
        });
        settle().await;

        fs::write(&file, "first").unwrap();
        assert!(changed(&receiver).await, "creating the file");

        write_atomic(&file, b"second", 0o600).unwrap();
        assert!(changed(&receiver).await, "replacing the file atomically");

        fs::write(&file, "third").unwrap();
        assert!(changed(&receiver).await, "writing the file in place");

        fs::remove_file(&file).unwrap();
        assert!(changed(&receiver).await, "removing the file");
    });
}

#[test]
fn dir_watch_reports_new_edited_and_trashed_sources() {
    App::test((), |mut app| async move {
        let dir = tempfile::tempdir().unwrap();
        let agents = dir.path().join("agents");
        let (sender, receiver) = async_channel::unbounded();
        let _probe = app.add_model(|ctx| Probe {
            _watcher: watch_dir(
                &agents,
                |path| path.extension().is_some_and(|ext| ext == "md"),
                ctx,
                move |_, _| {
                    let _ = sender.try_send(());
                },
            ),
        });
        settle().await;

        let source = agents.join("reviewer.md");
        fs::write(&source, "---\nname: reviewer\n---\nbody").unwrap();
        assert!(changed(&receiver).await, "creating a source");

        write_atomic(&source, b"---\nname: reviewer\n---\nedited", 0o644).unwrap();
        assert!(changed(&receiver).await, "replacing a source atomically");

        let trash = agents.join(".trash");
        fs::create_dir_all(&trash).unwrap();
        settle().await;
        while receiver.try_recv().is_ok() {}
        fs::rename(&source, trash.join("reviewer-20260101T000000.md")).unwrap();
        assert!(changed(&receiver).await, "moving a source to the trash");
    });
}
