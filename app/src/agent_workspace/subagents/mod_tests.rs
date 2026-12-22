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
