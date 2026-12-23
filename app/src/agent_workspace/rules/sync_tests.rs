use std::fs;

use super::*;
use crate::agent_workspace::ids::AccountName;
use crate::agent_workspace::rules::targets::{
    AccountLocation, DestinationScope, GlobalLocations, rules_destinations,
};
use crate::agent_workspace::settings::RulesTarget;

const SOURCE: &str = "# Rules\n\nCommit in English.\n\n::: agent claude\nUse worktrees.\n:::\n";

fn all_targets() -> Vec<RulesTarget> {
    enum_iterator::all::<RulesTarget>().collect()
}

fn destination(path: PathBuf, agent: RenderAgent, scope: DestinationScope) -> RulesDestination {
    RulesDestination {
        target: RulesTarget::Claude,
        agent,
        account_dir: match &scope {
            DestinationScope::Account(_) => {
                path.parent().and_then(Path::parent).map(Path::to_path_buf)
            }
            DestinationScope::Global => None,
        },
        scope,
        path,
    }
}

#[test]
fn writes_rendered_block_and_keeps_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# Personal\n").unwrap();

    let results = sync_rules(
        SOURCE,
        &[destination(
            path.clone(),
            RenderAgent::Claude,
            DestinationScope::Global,
        )],
    );

    assert_eq!(results[0].outcome, TargetOutcome::Written);
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.starts_with("# Personal\n\n<!-- warp:rules:begin -->\n# Rules"));
    assert!(written.contains("Use worktrees."));
    assert_eq!(
        fs::read_to_string(backup_path(&path)).unwrap(),
        "# Personal\n"
    );
}

#[test]
fn second_sync_is_unchanged_and_leaves_backup_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("AGENTS.md");
    let destinations = [destination(
        path.clone(),
        RenderAgent::Codex,
        DestinationScope::Global,
    )];

    assert_eq!(
        sync_rules(SOURCE, &destinations)[0].outcome,
        TargetOutcome::Written
    );
    assert!(!backup_path(&path).exists());
    assert!(!fs::read_to_string(&path).unwrap().contains("worktrees"));

    assert_eq!(
        sync_rules(SOURCE, &destinations)[0].outcome,
        TargetOutcome::Unchanged
    );
    assert!(!backup_path(&path).exists());
}

#[test]
fn global_destination_without_cli_dir_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let global = GlobalLocations::from_home(dir.path());
    let destinations = rules_destinations(&[], Some(&global), &all_targets());
    let results = sync_rules(SOURCE, &destinations);
    assert!(
        results
            .iter()
            .all(|result| matches!(result.outcome, TargetOutcome::Skipped(_)))
    );
    assert!(!dir.path().join(".gemini").exists());
}

#[test]
fn account_destinations_create_their_directories() {
    let dir = tempfile::tempdir().unwrap();
    let account = AccountLocation {
        name: AccountName::new("acme").unwrap(),
        dir: dir.path().join("accounts").join("acme"),
    };
    let destinations = rules_destinations(std::slice::from_ref(&account), None, &all_targets());
    let results = sync_rules(SOURCE, &destinations);
    assert!(
        results
            .iter()
            .all(|result| result.outcome == TargetOutcome::Written)
    );
    assert!(
        fs::read_to_string(account.claude_dir().join("CLAUDE.md"))
            .unwrap()
            .contains("Use worktrees.")
    );
    assert!(account.codex_dir().join("AGENTS.md").exists());
    assert_eq!(results[0].scope, "acme");
}

#[cfg(unix)]
#[test]
fn symlinked_destinations_write_the_real_file_once() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("shared").join("AGENTS.md");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, "# Shared\n").unwrap();
    let codex_dir = dir.path().join(".codex");
    let opencode_dir = dir.path().join("opencode");
    fs::create_dir_all(&codex_dir).unwrap();
    fs::create_dir_all(&opencode_dir).unwrap();
    std::os::unix::fs::symlink(&real, codex_dir.join("AGENTS.md")).unwrap();
    std::os::unix::fs::symlink(&real, opencode_dir.join("AGENTS.md")).unwrap();

    let results = sync_rules(
        SOURCE,
        &[
            destination(
                codex_dir.join("AGENTS.md"),
                RenderAgent::Codex,
                DestinationScope::Global,
            ),
            destination(
                opencode_dir.join("AGENTS.md"),
                RenderAgent::OpenCode,
                DestinationScope::Global,
            ),
        ],
    );

    assert_eq!(results[0].outcome, TargetOutcome::Written);
    assert_eq!(
        results[1].outcome,
        TargetOutcome::SameFileAs(codex_dir.join("AGENTS.md"))
    );
    assert!(
        fs::symlink_metadata(codex_dir.join("AGENTS.md"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::read_to_string(&real)
            .unwrap()
            .contains("<!-- warp:rules:begin -->")
    );
}

#[cfg(unix)]
#[test]
fn existing_file_mode_is_preserved() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# Personal\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

    write_managed_block(&path, "Rule A").unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn rules_source_is_created_from_template_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rules").join("RULES.md");
    ensure_rules_source(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), RULES_TEMPLATE);

    fs::write(&path, "# Mine\n").unwrap();
    ensure_rules_source(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Mine\n");
}

#[test]
fn results_round_trip_to_json() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state").join("rules_last.json");
    let results = vec![TargetResult {
        path: PathBuf::from("/Users/demo/.claude/CLAUDE.md"),
        agent: RenderAgent::Claude,
        scope: "global".to_owned(),
        outcome: TargetOutcome::Failed("denied".to_owned()),
        warnings: Vec::new(),
    }];
    save_results(&path, &results).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json[0]["agent"], "claude");
    assert_eq!(json[0]["outcome"]["kind"], "failed");
    assert_eq!(json[0]["outcome"]["detail"], "denied");
}

const FLOW_SOURCE: &str = "# Acme rules\n\nCommit in English.\n\n::: agent claude\nClaude only: use worktrees.\n:::\n\n::: agent codex\nCodex only: run the formatter.\n:::\n\n::: agent !codex\nEverything but Codex.\n:::\n";

#[test]
fn source_flows_to_every_account_file_with_agent_specific_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let accounts: Vec<AccountLocation> = ["acme", "globex"]
        .iter()
        .map(|name| AccountLocation {
            name: AccountName::new(*name).unwrap(),
            dir: dir.path().join("accounts").join(name),
        })
        .collect();
    let acme = &accounts[0];
    fs::create_dir_all(acme.claude_dir()).unwrap();
    fs::create_dir_all(acme.codex_dir()).unwrap();
    let claude_before = "# Personal Claude notes\n\n<!-- kit:nursery:begin -->\nold legacy rules\n<!-- kit:nursery:end -->\n\nKeep this tail.\n";
    let codex_before = "# Personal Codex notes\n";
    fs::write(acme.claude_dir().join("CLAUDE.md"), claude_before).unwrap();
    fs::write(acme.codex_dir().join("AGENTS.md"), codex_before).unwrap();

    let destinations = rules_destinations(&accounts, None, &all_targets());
    let results = sync_rules(FLOW_SOURCE, &destinations);

    assert_eq!(results.len(), 4);
    assert!(
        results
            .iter()
            .all(|result| result.outcome == TargetOutcome::Written)
    );

    let claude = fs::read_to_string(acme.claude_dir().join("CLAUDE.md")).unwrap();
    assert!(claude.starts_with("# Personal Claude notes\n\n<!-- warp:rules:begin -->\n"));
    assert!(claude.contains("Commit in English."));
    assert!(claude.contains("Claude only: use worktrees."));
    assert!(claude.contains("Everything but Codex."));
    assert!(!claude.contains("Codex only"));
    assert!(!claude.contains("old legacy rules"));
    assert!(!claude.contains("kit:nursery"));
    assert!(!claude.contains(":::"));
    assert!(claude.ends_with("<!-- warp:rules:end -->\n\nKeep this tail.\n"));
    assert_eq!(claude.matches("<!-- warp:rules:begin -->").count(), 1);
    assert_eq!(
        fs::read_to_string(backup_path(&acme.claude_dir().join("CLAUDE.md"))).unwrap(),
        claude_before
    );

    let codex = fs::read_to_string(acme.codex_dir().join("AGENTS.md")).unwrap();
    assert!(codex.starts_with("# Personal Codex notes\n\n<!-- warp:rules:begin -->\n"));
    assert!(codex.contains("Codex only: run the formatter."));
    assert!(!codex.contains("Claude only"));
    assert!(!codex.contains("Everything but Codex."));
    assert_eq!(
        fs::read_to_string(backup_path(&acme.codex_dir().join("AGENTS.md"))).unwrap(),
        codex_before
    );

    let globex = &accounts[1];
    let globex_claude = fs::read_to_string(globex.claude_dir().join("CLAUDE.md")).unwrap();
    assert!(globex_claude.contains("Claude only: use worktrees."));
    assert!(!backup_path(&globex.claude_dir().join("CLAUDE.md")).exists());

    let again = sync_rules(FLOW_SOURCE, &destinations);
    assert!(
        again
            .iter()
            .all(|result| result.outcome == TargetOutcome::Unchanged)
    );
    assert_eq!(
        fs::read_to_string(acme.claude_dir().join("CLAUDE.md")).unwrap(),
        claude
    );
}

#[test]
fn editing_the_source_updates_the_block_and_removes_a_dropped_section() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("AGENTS.md");
    fs::write(&path, "# Mine\n").unwrap();
    let destinations = [destination(
        path.clone(),
        RenderAgent::Codex,
        DestinationScope::Global,
    )];

    sync_rules(FLOW_SOURCE, &destinations);
    let results = sync_rules("# Acme rules\n\nOnly this remains.\n", &destinations);

    assert_eq!(results[0].outcome, TargetOutcome::Written);
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.starts_with("# Mine\n"));
    assert!(written.contains("Only this remains."));
    assert!(!written.contains("Codex only"));
    assert_eq!(written.matches("<!-- warp:rules:begin -->").count(), 1);
}

#[test]
fn template_has_no_marker_and_applies_idempotently() {
    use crate::agent_workspace::rules::managed_block::WARP_RULES_MARKERS;

    assert!(!RULES_TEMPLATE.contains(WARP_RULES_MARKERS.begin));
    assert!(!RULES_TEMPLATE.contains(WARP_RULES_MARKERS.end));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# Personal\n").unwrap();
    for agent in [RenderAgent::Claude, RenderAgent::Codex, RenderAgent::Gemini] {
        let rendered = render_for_agent(RULES_TEMPLATE, agent);
        write_managed_block(&path, &rendered).unwrap();
        let (second, _) = write_managed_block(&path, &rendered).unwrap();
        assert!(!second, "second apply changed the file for {agent:?}");
    }
    let destinations = [destination(
        path.clone(),
        RenderAgent::Claude,
        DestinationScope::Global,
    )];
    sync_rules(RULES_TEMPLATE, &destinations);
    assert_eq!(
        sync_rules(RULES_TEMPLATE, &destinations)[0].outcome,
        TargetOutcome::Unchanged
    );
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written.matches(WARP_RULES_MARKERS.begin).count(), 1);
    assert_eq!(written.matches(WARP_RULES_MARKERS.end).count(), 1);
}

#[test]
fn source_containing_a_marker_fails_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# Personal\n").unwrap();
    let source = "# Rules\n\nUse <!-- warp:rules:end --> carefully.\n";
    let results = sync_rules(
        source,
        &[destination(
            path.clone(),
            RenderAgent::Claude,
            DestinationScope::Global,
        )],
    );
    assert!(
        matches!(&results[0].outcome, TargetOutcome::Failed(reason) if reason.contains("marker"))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Personal\n");
    assert!(!backup_path(&path).exists());
}

#[test]
fn unterminated_blocks_fail_without_writing() {
    for begin in ["<!-- warp:rules:begin -->", "<!-- kit:nursery:begin -->"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let original = format!("# Personal\n\n{begin}\nkeep everything below\n\n## Mine\n");
        fs::write(&path, &original).unwrap();

        let results = sync_rules(
            SOURCE,
            &[destination(
                path.clone(),
                RenderAgent::Claude,
                DestinationScope::Global,
            )],
        );

        let TargetOutcome::Failed(reason) = &results[0].outcome else {
            panic!("expected a failure, got {:?}", results[0].outcome);
        };
        assert!(reason.contains(begin));
        assert!(results[0].outcome.summary().contains("no end marker"));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(!backup_path(&path).exists());
    }
}

#[test]
fn crlf_file_gets_a_crlf_block() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("AGENTS.md");
    fs::write(&path, "# Mine\r\nKeep.\r\n").unwrap();
    write_managed_block(&path, "Rule A\nRule B").unwrap();
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains("<!-- warp:rules:begin -->\r\nRule A\r\nRule B\r\n"));
    assert!(!written.replace("\r\n", "").contains('\n'));
}

#[test]
fn existing_different_backup_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# First\n").unwrap();
    fs::write(backup_path(&path), "the user's precious backup\n").unwrap();

    write_managed_block(&path, "Rule A").unwrap();

    assert_eq!(
        fs::read_to_string(backup_path(&path)).unwrap(),
        "the user's precious backup\n"
    );
    let stamped = timestamped_backups(&path).unwrap();
    assert_eq!(stamped.len(), 1);
    assert_eq!(fs::read_to_string(&stamped[0]).unwrap(), "# First\n");
}

#[test]
fn identical_backup_is_reused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(&path, "# First\n").unwrap();
    fs::write(backup_path(&path), "# First\n").unwrap();
    write_managed_block(&path, "Rule A").unwrap();
    assert!(timestamped_backups(&path).unwrap().is_empty());
}

#[test]
fn only_the_newest_timestamped_backups_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(backup_path(&path), "pinned\n").unwrap();
    for round in 0..(MAX_TIMESTAMPED_BACKUPS + 3) {
        fs::write(&path, format!("# Version {round}\n")).unwrap();
        write_backup(&path, format!("# Version {round}\n").as_bytes(), 0o644).unwrap();
    }
    let stamped = timestamped_backups(&path).unwrap();
    assert_eq!(stamped.len(), MAX_TIMESTAMPED_BACKUPS);
    assert_eq!(
        fs::read_to_string(stamped.last().unwrap()).unwrap(),
        format!("# Version {}\n", MAX_TIMESTAMPED_BACKUPS + 2)
    );
    assert_eq!(fs::read_to_string(&stamped[0]).unwrap(), "# Version 3\n");
    assert_eq!(fs::read_to_string(backup_path(&path)).unwrap(), "pinned\n");
}

#[test]
fn files_that_do_not_match_the_backup_stamp_are_never_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CLAUDE.md");
    fs::write(backup_path(&path), "pinned\n").unwrap();
    let mut foreign = Vec::new();
    for suffix in [
        "1",
        "old",
        "20261222T101010.123-",
        "20261222T101010.123-x",
        "20261222T101010",
        "20261222T101010.1234",
    ] {
        let file = dir.path().join(format!("CLAUDE.md.backup-{suffix}"));
        fs::write(&file, "the user's file\n").unwrap();
        foreign.push(file);
    }
    for round in 0..(MAX_TIMESTAMPED_BACKUPS + 3) {
        write_backup(&path, format!("# Version {round}\n").as_bytes(), 0o644).unwrap();
    }
    let stamped = timestamped_backups(&path).unwrap();
    assert_eq!(stamped.len(), MAX_TIMESTAMPED_BACKUPS);
    assert!(stamped.iter().all(|backup| !foreign.contains(backup)));
    for file in &foreign {
        assert_eq!(fs::read_to_string(file).unwrap(), "the user's file\n");
    }
}

#[test]
fn backup_stamps_match_the_generated_format() {
    assert!(is_backup_stamp("20261222T101010.123"));
    assert!(is_backup_stamp("20261222T101010.123-2"));
    let generated = chrono::Local::now().format(BACKUP_STAMP_FORMAT).to_string();
    assert!(is_backup_stamp(&generated));
    for invalid in ["", "1", "20261222T101010.123-", "20261222-101010.123"] {
        assert!(!is_backup_stamp(invalid), "{invalid}");
    }
}

#[cfg(unix)]
#[test]
fn account_destinations_refuse_symlinks() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("CLAUDE.md"), "# Not an account file\n").unwrap();
    fs::write(outside.join("AGENTS.md"), "# Not an account file\n").unwrap();
    let accounts: Vec<AccountLocation> = ["acme", "globex"]
        .iter()
        .map(|name| AccountLocation {
            name: AccountName::new(*name).unwrap(),
            dir: dir.path().join("accounts").join(name),
        })
        .collect();
    let acme = &accounts[0];
    fs::create_dir_all(&acme.dir).unwrap();
    symlink(&outside, acme.claude_dir()).unwrap();
    fs::create_dir_all(acme.codex_dir()).unwrap();
    symlink(
        outside.join("AGENTS.md"),
        acme.codex_dir().join("AGENTS.md"),
    )
    .unwrap();
    let globex = &accounts[1];
    fs::create_dir_all(globex.claude_dir()).unwrap();

    let results = sync_rules(SOURCE, &rules_destinations(&accounts, None, &all_targets()));

    assert!(
        matches!(&results[0].outcome, TargetOutcome::Failed(reason) if reason.contains("symbolic link"))
    );
    assert!(
        matches!(&results[1].outcome, TargetOutcome::Failed(reason) if reason.contains("symbolic link"))
    );
    assert_eq!(results[2].outcome, TargetOutcome::Written);
    assert_eq!(
        fs::read_to_string(outside.join("CLAUDE.md")).unwrap(),
        "# Not an account file\n"
    );
    assert_eq!(
        fs::read_to_string(outside.join("AGENTS.md")).unwrap(),
        "# Not an account file\n"
    );
}

#[test]
fn preview_renders_the_block_for_each_agent() {
    let source = "Limit {{max_parallel_subagents}}.\n\n::: agent claude\nClaude only.\n:::\n";
    let claude = preview_managed_block(source, RenderAgent::Claude, 4).unwrap();
    assert!(claude.starts_with("<!-- warp:rules:begin -->"), "{claude}");
    assert!(claude.contains("Limit 4."));
    assert!(claude.contains("Claude only."));
    let codex = preview_managed_block(source, RenderAgent::Codex, 4).unwrap();
    assert!(!codex.contains("Claude only."));
}

#[test]
fn preview_reports_markers_in_the_source() {
    let err =
        preview_managed_block("<!-- warp:rules:end -->\n", RenderAgent::Claude, 5).unwrap_err();
    assert!(err.contains("marker"), "{err}");
}

#[test]
fn save_rules_source_creates_and_keeps_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rules").join("RULES.md");
    save_rules_source(&path, "first").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        save_rules_source(&path, "second").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "second");
}

#[cfg(unix)]
#[test]
fn saving_a_symlinked_rules_source_writes_through_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("dotfiles").join("RULES.md");
    std::fs::create_dir_all(real.parent().unwrap()).unwrap();
    std::fs::write(&real, "old").unwrap();
    let link = dir.path().join("RULES.md");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    save_rules_source(&link, "new rules for Acme").unwrap();

    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        std::fs::read_to_string(&real).unwrap(),
        "new rules for Acme"
    );
}

#[test]
fn disk_changes_since_load_are_detected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("RULES.md");
    assert!(!rules_source_changed_on_disk(&path, None));
    std::fs::write(&path, "v1").unwrap();
    assert!(rules_source_changed_on_disk(&path, None));
    assert!(!rules_source_changed_on_disk(&path, Some("v1")));
    std::fs::write(&path, "v2").unwrap();
    assert!(rules_source_changed_on_disk(&path, Some("v1")));
}
