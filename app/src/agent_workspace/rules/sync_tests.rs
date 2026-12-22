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
