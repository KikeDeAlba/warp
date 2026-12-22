use std::fs;

use super::*;
use crate::agent_workspace::ids::AccountName;

const REVIEWER: &str = "---
name: reviewer
description: Reviews the diff.
tools: Read, Grep
---

Review the diff.
";

struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    input: SubagentSyncInput,
}

fn fixture(targets: &[SubagentTarget]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let warp = home.join(".warp-oss");
    fs::create_dir_all(warp.join("agents")).unwrap();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    let input = SubagentSyncInput {
        source_dir: warp.join("agents"),
        manifest_path: warp.join("state").join("subagents_manifest.json"),
        plugin_dir: warp.join("build").join("antigravity-plugin"),
        accounts: vec![AccountLocation {
            name: AccountName::new("acme").unwrap(),
            dir: warp.join("accounts").join("acme"),
        }],
        global: Some(GlobalLocations::from_home(&home)),
        targets: targets.to_vec(),
    };
    Fixture {
        _dir: dir,
        home,
        input,
    }
}

fn all_targets() -> Vec<SubagentTarget> {
    enum_iterator::all::<SubagentTarget>().collect()
}

#[test]
fn writes_every_format_and_skips_missing_cli_dirs() {
    let fixture = fixture(&all_targets());
    fs::write(fixture.input.source_dir.join("reviewer.md"), REVIEWER).unwrap();

    let report = sync_subagents(&fixture.input);

    assert_eq!(report.error, None);
    let account = &fixture.input.accounts[0];
    assert!(
        fs::read_to_string(account.claude_dir().join("agents").join("reviewer.md"))
            .unwrap()
            .starts_with("---\nname: reviewer\n")
    );
    let codex = fs::read_to_string(fixture.home.join(".codex/agents/reviewer.toml")).unwrap();
    assert!(codex.contains("shell_tool = false"));
    assert!(fixture.home.join(".claude/agents/reviewer.md").exists());
    let opencode = report
        .results
        .iter()
        .find(|result| result.target == SubagentTarget::OpenCode)
        .unwrap();
    assert!(matches!(opencode.outcome, TargetOutcome::Skipped(_)));
    assert!(!fixture.home.join(".config/opencode").exists());

    let plugin = report.antigravity.unwrap();
    assert!(plugin.needs_install);
    assert!(plugin.dir.join("agents").join("reviewer.md").exists());
}

#[test]
fn deleting_a_source_removes_its_owned_files() {
    let fixture = fixture(&[SubagentTarget::Claude, SubagentTarget::Codex]);
    let source = fixture.input.source_dir.join("reviewer.md");
    fs::write(&source, REVIEWER).unwrap();
    fs::write(
        fixture.input.source_dir.join("planner.md"),
        REVIEWER.replace("name: reviewer", "name: planner"),
    )
    .unwrap();
    sync_subagents(&fixture.input);
    let claude = fixture.home.join(".claude/agents/reviewer.md");
    assert!(claude.exists());

    fs::remove_file(&source).unwrap();
    let report = sync_subagents(&fixture.input);

    assert!(!claude.exists());
    assert!(!fixture.home.join(".codex/agents/reviewer.toml").exists());
    assert!(fixture.home.join(".claude/agents/planner.md").exists());
    assert!(
        report
            .removed
            .iter()
            .all(|(_, removal)| *removal == StaleRemoval::Deleted)
    );
    assert_eq!(report.removed.len(), 4);
}

#[test]
fn without_sources_nothing_is_touched() {
    let fixture = fixture(&all_targets());
    let source = fixture.input.source_dir.join("reviewer.md");
    fs::write(&source, REVIEWER).unwrap();
    sync_subagents(&fixture.input);
    let claude = fixture.home.join(".claude/agents/reviewer.md");
    let manifest_before = fs::read(&fixture.input.manifest_path).unwrap();

    fs::remove_file(&source).unwrap();
    let report = sync_subagents(&fixture.input);

    assert_eq!(report, SubagentSyncReport::default());
    assert!(claude.exists());
    assert_eq!(
        fs::read(&fixture.input.manifest_path).unwrap(),
        manifest_before
    );

    fs::remove_dir_all(&fixture.input.source_dir).unwrap();
    assert_eq!(
        sync_subagents(&fixture.input),
        SubagentSyncReport::default()
    );
}

#[test]
fn first_sync_without_sources_writes_nothing() {
    let fixture = fixture(&all_targets());
    let report = sync_subagents(&fixture.input);
    assert_eq!(report, SubagentSyncReport::default());
    assert!(!fixture.input.manifest_path.exists());
    assert!(!fixture.input.plugin_dir.exists());
    assert!(!fixture.input.accounts[0].dir.exists());
}

#[cfg(unix)]
#[test]
fn account_destinations_refuse_symlinked_folders() {
    use std::os::unix::fs::symlink;

    let fixture = fixture(&[SubagentTarget::Claude, SubagentTarget::Codex]);
    fs::write(fixture.input.source_dir.join("reviewer.md"), REVIEWER).unwrap();
    let outside = fixture.home.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let account = &fixture.input.accounts[0];
    fs::create_dir_all(account.claude_dir()).unwrap();
    symlink(&outside, account.claude_dir().join("agents")).unwrap();
    fs::create_dir_all(&account.dir).unwrap();
    symlink(&outside, account.codex_dir()).unwrap();

    let report = sync_subagents(&fixture.input);

    let account_results: Vec<_> = report
        .results
        .iter()
        .filter(|result| result.scope == "acme")
        .collect();
    assert_eq!(account_results.len(), 2);
    for result in account_results {
        assert!(
            matches!(&result.outcome, TargetOutcome::Failed(reason) if reason.contains("symbolic link")),
            "{result:?}"
        );
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    assert!(fixture.home.join(".claude/agents/reviewer.md").exists());
}

#[cfg(unix)]
#[test]
fn global_destinations_follow_symlinked_folders() {
    use std::os::unix::fs::symlink;

    let fixture = fixture(&[SubagentTarget::Claude]);
    fs::write(fixture.input.source_dir.join("reviewer.md"), REVIEWER).unwrap();
    let dotfiles = fixture.home.join("dotfiles").join("claude-agents");
    fs::create_dir_all(&dotfiles).unwrap();
    symlink(&dotfiles, fixture.home.join(".claude/agents")).unwrap();

    sync_subagents(&fixture.input);

    assert!(dotfiles.join("reviewer.md").exists());
}

#[test]
fn invalid_source_keeps_previous_files() {
    let fixture = fixture(&[SubagentTarget::Claude]);
    let source = fixture.input.source_dir.join("reviewer.md");
    fs::write(&source, REVIEWER).unwrap();
    sync_subagents(&fixture.input);

    fs::write(&source, "---\nname: reviewer\n---\nmissing description\n").unwrap();
    let report = sync_subagents(&fixture.input);

    assert!(fixture.home.join(".claude/agents/reviewer.md").exists());
    assert!(report.removed.is_empty());
    assert!(!report.sources[0].is_valid());
}

#[test]
fn user_files_are_reported_not_overwritten() {
    let fixture = fixture(&[SubagentTarget::Claude]);
    fs::write(fixture.input.source_dir.join("reviewer.md"), REVIEWER).unwrap();
    let own = fixture.home.join(".claude/agents/reviewer.md");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "my own reviewer").unwrap();

    let report = sync_subagents(&fixture.input);

    assert_eq!(fs::read_to_string(&own).unwrap(), "my own reviewer");
    let global = report
        .results
        .iter()
        .find(|result| result.path == own)
        .unwrap();
    assert_eq!(
        global.outcome,
        TargetOutcome::Failed("exists and not managed by Warp".to_owned())
    );
}

#[test]
fn installed_plugin_is_not_reinstalled_until_it_changes() {
    let fixture = fixture(&[SubagentTarget::Antigravity]);
    let source = fixture.input.source_dir.join("reviewer.md");
    fs::write(&source, REVIEWER).unwrap();
    let first = sync_subagents(&fixture.input).antigravity.unwrap();
    record_installed_plugin(&fixture.input.manifest_path, &first.hash).unwrap();

    assert!(
        !sync_subagents(&fixture.input)
            .antigravity
            .unwrap()
            .needs_install
    );

    fs::write(&source, REVIEWER.replace("Review the diff.", "Review it.")).unwrap();
    assert!(
        sync_subagents(&fixture.input)
            .antigravity
            .unwrap()
            .needs_install
    );
}

#[test]
fn one_source_renders_claude_codex_and_opencode_files() {
    let fixture = fixture(&all_targets());
    fs::create_dir_all(fixture.home.join(".config/opencode")).unwrap();
    fs::write(
        fixture.input.source_dir.join("reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews the Acme diff.\ntools: Read, Grep\nmodel: opus\neffort: max\n---\n\nReview the diff for Acme.\n",
    )
    .unwrap();

    let report = sync_subagents(&fixture.input);

    assert_eq!(report.error, None);
    let claude = fs::read_to_string(fixture.home.join(".claude/agents/reviewer.md")).unwrap();
    assert!(claude.starts_with("---\nname: reviewer\n"));
    assert!(claude.contains("description: Reviews the Acme diff."));
    assert!(claude.contains("Review the diff for Acme."));

    let codex = fs::read_to_string(fixture.home.join(".codex/agents/reviewer.toml")).unwrap();
    let parsed: toml::Value = toml::from_str(&codex).unwrap();
    assert_eq!(parsed["name"].as_str(), Some("reviewer"));
    assert_eq!(
        parsed["description"].as_str(),
        Some("Reviews the Acme diff.")
    );
    assert_eq!(parsed["model_reasoning_effort"].as_str(), Some("xhigh"));
    assert_eq!(parsed["features"]["shell_tool"].as_bool(), Some(false));
    assert!(
        parsed["developer_instructions"]
            .as_str()
            .unwrap()
            .contains("Review the diff for Acme.")
    );

    let opencode =
        fs::read_to_string(fixture.home.join(".config/opencode/agents/reviewer.md")).unwrap();
    assert!(opencode.contains("mode: subagent"));
    assert!(opencode.contains("description: \"Reviews the Acme diff.\""));
    assert!(opencode.contains("bash: deny"));
    assert!(opencode.contains("edit: deny"));
    assert!(opencode.contains("Review the diff for Acme."));

    let account = &fixture.input.accounts[0];
    assert!(
        account
            .codex_dir()
            .join("agents")
            .join("reviewer.toml")
            .exists()
    );
}
