use futures::FutureExt as _;

use super::*;
use crate::agent_workspace::subagents::sync::AntigravityPlugin;

fn report_with_plugin(dir: &std::path::Path) -> SubagentSyncReport {
    SubagentSyncReport {
        antigravity: Some(AntigravityPlugin {
            dir: dir.to_path_buf(),
            hash: "abc".to_owned(),
            needs_install: true,
        }),
        ..SubagentSyncReport::default()
    }
}

#[test]
fn missing_agy_skips_the_install_instead_of_failing() {
    let dir = tempfile::tempdir().unwrap();
    let empty_path = dir.path().join("bin");
    std::fs::create_dir_all(&empty_path).unwrap();
    let mut report = report_with_plugin(&dir.path().join("plugin"));
    let path_env = Some(empty_path.to_string_lossy().into_owned());

    futures::executor::block_on(install_antigravity(
        &mut report,
        &dir.path().join("manifest.json"),
        futures::future::ready(path_env).boxed(),
    ));

    assert_eq!(report.results.len(), 1);
    assert_eq!(
        report.results[0].outcome,
        TargetOutcome::Skipped(AGY_MISSING_REASON.to_owned())
    );
    assert!(!report.results[0].outcome.is_failure());
    assert!(!dir.path().join("manifest.json").exists());
}

#[test]
fn unchanged_plugin_is_not_reinstalled() {
    let dir = tempfile::tempdir().unwrap();
    let mut report = report_with_plugin(&dir.path().join("plugin"));
    report.antigravity.as_mut().unwrap().needs_install = false;

    futures::executor::block_on(install_antigravity(
        &mut report,
        &dir.path().join("manifest.json"),
        futures::future::ready(None).boxed(),
    ));

    assert_eq!(report.results[0].outcome, TargetOutcome::Unchanged);
}

mod auto_sync {
    use std::fs;
    use std::time::Duration;

    use futures::future::{Either, select};
    use serial_test::serial;
    use settings::Setting as _;
    use warp_core::features::FeatureFlag;
    use warpui::r#async::Timer;
    use warpui::{App, SingletonEntity as _};

    use super::super::*;
    use crate::test_util::settings::initialize_settings_for_tests;

    const WAIT: Duration = Duration::from_secs(10);
    const QUIET: Duration = Duration::from_secs(3);
    const SOURCE: &str =
        "---\nname: reviewer\ndescription: Reviews Acme code\n---\nReview carefully.\n";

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

    async fn next_sync(
        receiver: &async_channel::Receiver<SubagentSyncEvent>,
        wait: Duration,
    ) -> bool {
        loop {
            let event = Box::pin(receiver.recv());
            let timeout = Box::pin(Timer::after(wait));
            match select(event, timeout).await {
                Either::Left((Ok(SubagentSyncEvent::Synced), _)) => return true,
                Either::Left((Ok(SubagentSyncEvent::Started), _)) => continue,
                Either::Left((Err(_), _)) | Either::Right(_) => return false,
            }
        }
    }

    fn start(app: &mut App, auto: bool) -> async_channel::Receiver<SubagentSyncEvent> {
        initialize_settings_for_tests(app);
        app.update(|ctx| {
            AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                let _ = settings.auto_sync.set_value(auto, ctx);
            });
        });
        let sync = app.add_singleton_model(|_| SubagentSync::new());
        let (sender, receiver) = async_channel::unbounded();
        app.update(|ctx| {
            ctx.subscribe_to_model(&sync, move |_, event, _| {
                let _ = sender.try_send(event.clone());
            });
        });
        sync.update(app, |sync, ctx| sync.start(ctx));
        receiver
    }

    #[test]
    #[serial]
    fn auto_sync_follows_new_and_edited_subagent_sources() {
        let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
        let home = tempfile::tempdir().unwrap();
        let _home = HomeGuard::set(home.path());
        let paths = WorkspacePaths::from_app().unwrap();
        assert!(paths.root().starts_with(home.path()));
        assert!(!paths.subagents_source_dir().exists());
        fs::create_dir_all(home.path().join(".claude")).unwrap();
        let target = home
            .path()
            .join(".claude")
            .join("agents")
            .join("reviewer.md");

        App::test((), |mut app| async move {
            let receiver = start(&mut app, true);
            assert!(next_sync(&receiver, WAIT).await, "startup sync");
            Timer::after(Duration::from_millis(700)).await;
            while receiver.try_recv().is_ok() {}

            fs::write(paths.subagents_source_dir().join("reviewer.md"), SOURCE).unwrap();
            assert!(next_sync(&receiver, WAIT).await, "creating a source");
            assert!(target.exists());

            Timer::after(Duration::from_millis(700)).await;
            while receiver.try_recv().is_ok() {}
            fs::write(
                paths.subagents_source_dir().join("reviewer.md"),
                SOURCE.replace("carefully", "twice"),
            )
            .unwrap();
            assert!(next_sync(&receiver, WAIT).await, "editing a source");
            assert!(fs::read_to_string(&target).unwrap().contains("twice"));
        });
    }

    #[test]
    #[serial]
    fn manual_mode_ignores_subagent_source_changes() {
        let _flag = FeatureFlag::AgentWorkspace.override_enabled(true);
        let home = tempfile::tempdir().unwrap();
        let _home = HomeGuard::set(home.path());
        let paths = WorkspacePaths::from_app().unwrap();
        let target = home
            .path()
            .join(".claude")
            .join("agents")
            .join("reviewer.md");

        App::test((), |mut app| async move {
            let receiver = start(&mut app, false);
            Timer::after(Duration::from_millis(700)).await;
            while receiver.try_recv().is_ok() {}

            fs::write(paths.subagents_source_dir().join("reviewer.md"), SOURCE).unwrap();
            assert!(!next_sync(&receiver, QUIET).await);
            assert!(!target.exists());
        });
    }
}
