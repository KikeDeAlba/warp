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
    let claude_before = "# Personal Claude notes\n\n<!-- kit:nursery:begin -->\nold nursery rules\n<!-- kit:nursery:end -->\n\nKeep this tail.\n";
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
    assert!(!claude.contains("old nursery rules"));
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
