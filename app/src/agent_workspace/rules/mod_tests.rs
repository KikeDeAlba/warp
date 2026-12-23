use std::fs;
use std::time::Duration;

use futures::future::{Either, select};
use serial_test::serial;
use warp_core::features::FeatureFlag;
use warpui::r#async::Timer;
use warpui::{App, ModelHandle};

use super::*;
use crate::test_util::settings::initialize_settings_for_tests;

const WAIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_secs(3);

struct HomeGuard(Option<std::ffi::OsString>);

impl HomeGuard {
    fn set(home: &std::path::Path) -> Self {
        let previous = std::env::var_os("HOME");
        // SAFETY: serial tests; nextest also runs each test in its own process.
        unsafe { std::env::set_var("HOME", home) };
        Self(previous)
    }
}

impl Drop for HomeGuard {
    fn drop(&mut self) {
        // SAFETY: see `HomeGuard::set`.
        match self.0.take() {
            Some(home) => unsafe { std::env::set_var("HOME", home) },
            None => unsafe { std::env::remove_var("HOME") },
        }
    }
}

async fn next_sync(receiver: &async_channel::Receiver<RulesSyncEvent>, wait: Duration) -> bool {
    loop {
        let event = Box::pin(receiver.recv());
        let timeout = Box::pin(Timer::after(wait));
        match select(event, timeout).await {
            Either::Left((Ok(RulesSyncEvent::Synced), _)) => return true,
            Either::Left((Ok(RulesSyncEvent::Started), _)) => continue,
            Either::Left((Err(_), _)) | Either::Right(_) => return false,
        }
    }
}

fn drain(receiver: &async_channel::Receiver<RulesSyncEvent>) {
    while receiver.try_recv().is_ok() {}
}

fn start_sync(
    app: &mut App,
    auto: bool,
) -> (
    ModelHandle<RulesSync>,
    async_channel::Receiver<RulesSyncEvent>,
) {
    initialize_settings_for_tests(app);
    app.update(|ctx| {
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            let _ = settings.auto_sync.set_value(auto, ctx);
        });
    });
    let sync = app.add_singleton_model(|_| RulesSync::new());
    let (sender, receiver) = async_channel::unbounded();
    app.update(|ctx| {
        ctx.subscribe_to_model(&sync, move |_, event, _| {
            let _ = sender.try_send(event.clone());
        });
    });
    sync.update(app, |sync, ctx| sync.start(ctx));
    (sync, receiver)
}

fn global_claude_file(home: &std::path::Path) -> PathBuf {
    home.join(".claude").join("CLAUDE.md")
}

#[test]
#[serial]
fn auto_sync_follows_rules_source_created_after_startup_and_later_edits() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    let home = tempfile::tempdir().unwrap();
    let _home = HomeGuard::set(home.path());
    let paths = WorkspacePaths::from_app().unwrap();
    assert!(paths.root().starts_with(home.path()));
    assert!(!paths.rules_source().parent().unwrap().exists());
    fs::create_dir_all(home.path().join(".claude")).unwrap();

    App::test((), |mut app| async move {
        let (sync, receiver) = start_sync(&mut app, true);
        assert!(next_sync(&receiver, WAIT).await, "startup sync");
        sync.read(&app, |sync, _| {
            assert_eq!(sync.status(), &RulesSyncStatus::SourceMissing);
        });
        Timer::after(Duration::from_millis(700)).await;
        drain(&receiver);

        fs::write(
            paths.rules_source(),
            "# Rules\n\nAt most {{max_parallel_subagents}}.\n",
        )
        .unwrap();
        assert!(next_sync(&receiver, WAIT).await, "creating the source");
        let written = fs::read_to_string(global_claude_file(home.path())).unwrap();
        assert!(written.contains("At most 5."), "{written}");

        Timer::after(Duration::from_millis(700)).await;
        drain(&receiver);
        fs::write(paths.rules_source(), "# Rules\n\nEdited by Acme.\n").unwrap();
        assert!(next_sync(&receiver, WAIT).await, "editing the source");
        let written = fs::read_to_string(global_claude_file(home.path())).unwrap();
        assert!(written.contains("Edited by Acme."), "{written}");
    });
}

#[test]
#[serial]
fn manual_mode_ignores_source_changes() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
    let home = tempfile::tempdir().unwrap();
    let _home = HomeGuard::set(home.path());
    let paths = WorkspacePaths::from_app().unwrap();

    App::test((), |mut app| async move {
        let (_sync, receiver) = start_sync(&mut app, false);
        Timer::after(Duration::from_millis(700)).await;
        drain(&receiver);

        fs::write(paths.rules_source(), "# Rules\n\nAcme only.\n").unwrap();
        assert!(!next_sync(&receiver, QUIET).await);
        assert!(!global_claude_file(home.path()).exists());
    });
}
