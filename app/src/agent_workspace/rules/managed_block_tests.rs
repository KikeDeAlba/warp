use super::*;

const BEGIN: &str = "<!-- warp:rules:begin -->";
const END: &str = "<!-- warp:rules:end -->";

fn block(content: &str) -> String {
    format!("{BEGIN}\n{content}\n{END}")
}

#[test]
fn no_marker_appends() {
    let original = "# Mine\n\nKeep this.\n";
    let outcome = apply_managed_block(Some(original), "Rule A");
    assert_eq!(
        outcome.content,
        format!("# Mine\n\nKeep this.\n\n{}\n", block("Rule A"))
    );
    assert!(outcome.changed);
    assert!(outcome.warnings.is_empty());
}

#[test]
fn upsert_is_idempotent_and_replaces_in_place() {
    let once = apply_managed_block(Some("# Mine\n\nKeep this.\n"), "Rule A").content;
    let again = apply_managed_block(Some(&once), "Rule A");
    assert_eq!(again.content, once);
    assert!(!again.changed);

    let changed = apply_managed_block(Some(&once), "Rule B").content;
    assert_eq!(managed_block_content(&changed), Some("Rule B"));
    assert_eq!(changed.matches(BEGIN).count(), 1);
}

#[test]
fn empty_file_gets_block() {
    assert_eq!(
        apply_managed_block(Some(""), "Rule A").content,
        format!("{}\n", block("Rule A"))
    );
    let missing = apply_managed_block(None, "Rule A");
    assert_eq!(missing.content, format!("{}\n", block("Rule A")));
    assert!(missing.changed);
}

#[test]
fn replaces_between_markers_preserving_outside() {
    let original = format!("before  \n{}\n  after\n", block("old"));
    let outcome = apply_managed_block(Some(&original), "\n\nnew\n\n");
    assert_eq!(
        outcome.content,
        format!("before  \n{}\n  after\n", block("new"))
    );
}

#[test]
fn missing_end_replaces_to_eof_with_warning() {
    let broken = format!("Intro\n\n{BEGIN}\nold rule\nmore old text\n");
    let fixed = apply_managed_block(Some(&broken), "Rule A");
    assert_eq!(fixed.content, format!("Intro\n\n{}\n", block("Rule A")));
    assert_eq!(
        fixed.warnings,
        vec![ManagedBlockWarning::MissingEnd { marker: BEGIN }]
    );
    assert!(fixed.warnings[0].to_string().contains("no end marker"));

    let again = apply_managed_block(Some(&fixed.content), "Rule A");
    assert!(again.warnings.is_empty());
    assert!(!again.changed);
}

#[test]
fn unchanged_content_reports_not_changed() {
    let content = format!("{}\n", block("Rule A"));
    let outcome = apply_managed_block(Some(&content), "Rule A\n");
    assert!(!outcome.changed);
    assert_eq!(outcome.content, content);
}

#[test]
fn legacy_block_is_removed_and_replaced_in_place() {
    let original = "# Personal\n\n<!-- kit:nursery:begin -->\nold nursery rules\n<!-- kit:nursery:end -->\n\n## Tail\n";
    let outcome = apply_managed_block(Some(original), "Rule A");
    assert_eq!(
        outcome.content,
        format!("# Personal\n\n{}\n\n## Tail\n", block("Rule A"))
    );
    assert_eq!(
        outcome.warnings,
        vec![ManagedBlockWarning::LegacyBlockRemoved {
            marker: "<!-- kit:nursery:begin -->"
        }]
    );
}

#[test]
fn legacy_block_is_removed_cleanly_when_warp_block_exists() {
    let original = format!(
        "# Personal\n\n<!-- kit:nursery:begin -->\nold\n<!-- kit:nursery:end -->\n\n{}\n",
        block("Rule A")
    );
    let outcome = apply_managed_block(Some(&original), "Rule A");
    assert_eq!(
        outcome.content,
        format!("# Personal\n\n{}\n", block("Rule A"))
    );
    assert!(outcome.changed);
}

#[test]
fn unterminated_legacy_block_is_removed_to_eof() {
    let original = "# Personal\n\n<!-- kit:nursery:begin -->\nold\n";
    let outcome = apply_managed_block(Some(original), "Rule A");
    assert_eq!(
        outcome.content,
        format!("# Personal\n\n{}\n", block("Rule A"))
    );
    assert!(outcome.warnings.contains(&ManagedBlockWarning::MissingEnd {
        marker: "<!-- kit:nursery:begin -->"
    }));
}

#[test]
fn incomplete_block_has_no_content() {
    assert_eq!(managed_block_content(&format!("{BEGIN}\nx")), None);
    assert_eq!(managed_block_content("plain"), None);
}
