use super::*;

const BEGIN: &str = "<!-- warp:rules:begin -->";
const END: &str = "<!-- warp:rules:end -->";

fn block(content: &str) -> String {
    format!("{BEGIN}\n{content}\n{END}")
}

#[test]
fn no_marker_appends() {
    let original = "# Mine\n\nKeep this.\n";
    let outcome = apply_managed_block(Some(original), "Rule A").unwrap();
    assert_eq!(
        outcome.content,
        format!("# Mine\n\nKeep this.\n\n{}\n", block("Rule A"))
    );
    assert!(outcome.changed);
    assert!(outcome.warnings.is_empty());
}

#[test]
fn upsert_is_idempotent_and_replaces_in_place() {
    let once = apply_managed_block(Some("# Mine\n\nKeep this.\n"), "Rule A")
        .unwrap()
        .content;
    let again = apply_managed_block(Some(&once), "Rule A").unwrap();
    assert_eq!(again.content, once);
    assert!(!again.changed);

    let changed = apply_managed_block(Some(&once), "Rule B").unwrap().content;
    assert_eq!(managed_block_content(&changed), Some("Rule B"));
    assert_eq!(changed.matches(BEGIN).count(), 1);
}

#[test]
fn empty_file_gets_block() {
    assert_eq!(
        apply_managed_block(Some(""), "Rule A").unwrap().content,
        format!("{}\n", block("Rule A"))
    );
    let missing = apply_managed_block(None, "Rule A").unwrap();
    assert_eq!(missing.content, format!("{}\n", block("Rule A")));
    assert!(missing.changed);
}

#[test]
fn replaces_between_markers_preserving_outside() {
    let original = format!("before  \n{}\n  after\n", block("old"));
    let outcome = apply_managed_block(Some(&original), "\n\nnew\n\n").unwrap();
    assert_eq!(
        outcome.content,
        format!("before  \n{}\n  after\n", block("new"))
    );
}

#[test]
fn missing_end_is_rejected_without_output() {
    let broken = format!("Intro\n\n{BEGIN}\nold rule\nmore old text\n");
    let error = apply_managed_block(Some(&broken), "Rule A").unwrap_err();
    assert_eq!(error, ManagedBlockError::MissingEnd { marker: BEGIN });
    assert!(error.to_string().contains("no end marker"));
}

#[test]
fn unchanged_content_reports_not_changed() {
    let content = format!("{}\n", block("Rule A"));
    let outcome = apply_managed_block(Some(&content), "Rule A\n").unwrap();
    assert!(!outcome.changed);
    assert_eq!(outcome.content, content);
}

#[test]
fn legacy_block_is_removed_and_replaced_in_place() {
    let original = "# Personal\n\n<!-- kit:nursery:begin -->\nold legacy rules\n<!-- kit:nursery:end -->\n\n## Tail\n";
    let outcome = apply_managed_block(Some(original), "Rule A").unwrap();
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
    let outcome = apply_managed_block(Some(&original), "Rule A").unwrap();
    assert_eq!(
        outcome.content,
        format!("# Personal\n\n{}\n", block("Rule A"))
    );
    assert!(outcome.changed);
}

#[test]
fn unterminated_legacy_block_is_rejected() {
    let original = "# Personal\n\n<!-- kit:nursery:begin -->\nold\n";
    assert_eq!(
        apply_managed_block(Some(original), "Rule A").unwrap_err(),
        ManagedBlockError::MissingEnd {
            marker: "<!-- kit:nursery:begin -->"
        }
    );
}

#[test]
fn incomplete_block_has_no_content() {
    assert_eq!(managed_block_content(&format!("{BEGIN}\nx")), None);
    assert_eq!(managed_block_content("plain"), None);
}

#[test]
fn markers_only_count_as_whole_lines() {
    let original = format!("Mentions `{BEGIN}` inline.\n");
    let outcome = apply_managed_block(Some(&original), "Rule A").unwrap();
    assert_eq!(
        outcome.content,
        format!("Mentions `{BEGIN}` inline.\n\n{}\n", block("Rule A"))
    );
    let again = apply_managed_block(Some(&outcome.content), "Rule A").unwrap();
    assert!(!again.changed);
}

#[test]
fn indented_marker_lines_are_recognized() {
    let original = format!("Intro\n  {BEGIN}  \nold\n\t{END}\nTail\n");
    let outcome = apply_managed_block(Some(&original), "new").unwrap();
    assert_eq!(outcome.content, format!("Intro\n{}\nTail\n", block("new")));
}

#[test]
fn rendered_content_with_a_marker_is_rejected() {
    for marker in [BEGIN, END, "<!-- kit:nursery:end -->"] {
        let rendered = format!("Rule A\n{marker}\n");
        assert_eq!(
            apply_managed_block(Some("# Mine\n"), &rendered).unwrap_err(),
            ManagedBlockError::MarkerInContent { marker }
        );
    }
}

#[test]
fn crlf_files_get_a_crlf_block() {
    let original = "# Mine\r\n\r\nKeep this.\r\n";
    let outcome = apply_managed_block(Some(original), "Rule A\nRule B\n").unwrap();
    assert_eq!(
        outcome.content,
        format!("# Mine\r\n\r\nKeep this.\r\n\r\n{BEGIN}\r\nRule A\r\nRule B\r\n{END}\r\n")
    );
    assert!(!outcome.content.replace("\r\n", "").contains('\n'));
    let again = apply_managed_block(Some(&outcome.content), "Rule A\nRule B").unwrap();
    assert!(!again.changed);
    assert_eq!(
        managed_block_content(&outcome.content),
        Some("Rule A\r\nRule B")
    );
}

#[test]
fn lf_files_keep_lf_even_for_crlf_rendered_content() {
    let outcome = apply_managed_block(Some("# Mine\n"), "Rule A\r\nRule B").unwrap();
    assert!(!outcome.content.contains('\r'));
}

#[test]
fn bom_before_the_first_marker_is_kept_and_the_block_replaced() {
    let original = format!("\u{feff}{}\nTail\n", block("old"));
    let outcome = apply_managed_block(Some(&original), "new").unwrap();
    assert_eq!(outcome.content, format!("\u{feff}{}\nTail\n", block("new")));
    assert_eq!(outcome.content.matches(BEGIN).count(), 1);
    assert_eq!(managed_block_content(&outcome.content), Some("new"));
    let again = apply_managed_block(Some(&outcome.content), "new").unwrap();
    assert!(!again.changed);
    assert_eq!(again.content, outcome.content);
}

#[test]
fn bom_only_file_gets_the_block_after_the_bom() {
    let outcome = apply_managed_block(Some("\u{feff}"), "Rule A").unwrap();
    assert_eq!(outcome.content, format!("\u{feff}{}\n", block("Rule A")));
}

#[test]
fn later_warp_blocks_are_removed_and_the_first_updated() {
    let original = format!(
        "Intro\n\n{}\n\nMiddle\n\n{}\n\nTail\n\n{}\n",
        block("one"),
        block("two"),
        block("three")
    );
    let outcome = apply_managed_block(Some(&original), "new").unwrap();
    assert_eq!(
        outcome.content,
        format!("Intro\n\n{}\n\nMiddle\n\nTail\n", block("new"))
    );
    let again = apply_managed_block(Some(&outcome.content), "new").unwrap();
    assert!(!again.changed);
}

#[test]
fn unterminated_later_warp_block_is_rejected() {
    let original = format!("{}\n\n{BEGIN}\nleft open\n", block("one"));
    assert_eq!(
        apply_managed_block(Some(&original), "new").unwrap_err(),
        ManagedBlockError::MissingEnd { marker: BEGIN }
    );
}
