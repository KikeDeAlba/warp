use super::*;

#[test]
fn toggled_adds_and_removes_in_declaration_order() {
    let all: Vec<RulesTarget> = enum_iterator::all::<RulesTarget>().collect();
    let without_codex = toggled(&all, RulesTarget::Codex);
    assert_eq!(
        without_codex,
        vec![
            RulesTarget::Claude,
            RulesTarget::OpenCode,
            RulesTarget::Gemini
        ]
    );
    assert_eq!(
        toggled(&[RulesTarget::Gemini], RulesTarget::Claude),
        vec![RulesTarget::Claude, RulesTarget::Gemini]
    );
    assert_eq!(toggled(&without_codex, RulesTarget::Codex), all);
}

#[test]
fn sync_status_label_prefers_running_then_failure() {
    assert_eq!(sync_status_label(true, None, Some("x")), "Syncing…");
    assert_eq!(
        sync_status_label(false, Some("10:00:00".to_owned()), Some("denied")),
        "Last sync failed: denied"
    );
    assert_eq!(
        sync_status_label(false, Some("10:00:00".to_owned()), None),
        "Last synced at 10:00:00"
    );
    assert_eq!(sync_status_label(false, None, None), "Not synced yet");
}

#[test]
fn missing_source_offers_to_create_it() {
    assert_eq!(source_button_label(false), "Create RULES.md");
    assert_eq!(source_button_label(true), "Edit");
}
