use std::path::PathBuf;

use super::*;

fn acme() -> AccountLocation {
    AccountLocation {
        name: AccountName::new("acme").unwrap(),
        dir: PathBuf::from("/Users/demo/.warp-oss/accounts/acme"),
    }
}

fn all_targets() -> Vec<RulesTarget> {
    enum_iterator::all::<RulesTarget>().collect()
}

#[test]
fn accounts_get_claude_and_codex_files() {
    let destinations = rules_destinations(&[acme()], None, &all_targets());
    let paths: Vec<_> = destinations.iter().map(|d| d.path.clone()).collect();
    assert_eq!(
        paths,
        vec![
            PathBuf::from("/Users/demo/.warp-oss/accounts/acme/claude/CLAUDE.md"),
            PathBuf::from("/Users/demo/.warp-oss/accounts/acme/codex/AGENTS.md"),
        ]
    );
    assert_eq!(destinations[0].agent, RenderAgent::Claude);
    assert_eq!(destinations[1].agent, RenderAgent::Codex);
}

#[test]
fn global_locations_cover_every_cli() {
    let global = GlobalLocations::from_home(&PathBuf::from("/Users/demo"));
    let destinations = rules_destinations(&[], Some(&global), &all_targets());
    let paths: Vec<_> = destinations.iter().map(|d| d.path.clone()).collect();
    assert_eq!(
        paths,
        vec![
            PathBuf::from("/Users/demo/.claude/CLAUDE.md"),
            PathBuf::from("/Users/demo/.codex/AGENTS.md"),
            PathBuf::from("/Users/demo/.config/opencode/AGENTS.md"),
            PathBuf::from("/Users/demo/.gemini/GEMINI.md"),
        ]
    );
    assert!(
        destinations
            .iter()
            .all(|d| d.scope == DestinationScope::Global)
    );
    assert_eq!(destinations[3].agent, RenderAgent::Gemini);
}

#[test]
fn disabled_targets_are_filtered() {
    let global = GlobalLocations::from_home(&PathBuf::from("/Users/demo"));
    let destinations = rules_destinations(&[acme()], Some(&global), &[RulesTarget::Codex]);
    assert_eq!(destinations.len(), 2);
    assert!(
        destinations
            .iter()
            .all(|d| d.target == RulesTarget::Codex)
    );
}
