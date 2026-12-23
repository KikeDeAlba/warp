use super::*;

fn summary(id: &str) -> NoteSummary {
    NoteSummary {
        id: id.to_owned(),
        title: format!("Note {id}"),
        kind: "fact".to_owned(),
        pinned: false,
        until: None,
        created_at: None,
        updated_at: Some("2026-12-02T10:00:00Z".to_owned()),
    }
}

fn pending(id: &str, suggested: &[&str]) -> PendingNote {
    PendingNote {
        id: id.to_owned(),
        kind: "decision".to_owned(),
        title: None,
        snippet: None,
        created_at: None,
        source: None,
        suggested_brains: suggested.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn ids(notes: &[NoteSummary]) -> Vec<&str> {
    notes.iter().map(|note| note.id.as_str()).collect()
}

#[test]
fn first_page_replaces_and_next_page_appends_without_duplicates() {
    let first = merge_page(vec![summary("old")], vec![summary("a"), summary("b")], 0);
    assert_eq!(ids(&first), vec!["a", "b"]);

    let next = merge_page(first, vec![summary("b"), summary("c")], 2);
    assert_eq!(ids(&next), vec!["a", "b", "c"]);
}

#[test]
fn page_after_a_removal_does_not_keep_stale_rows() {
    let rows = vec![summary("a"), summary("b"), summary("c")];
    let merged = merge_page(rows, vec![summary("d")], 2);
    assert_eq!(ids(&merged), vec!["a", "b", "d"]);
}

#[test]
fn load_more_shows_only_while_rows_are_missing() {
    assert!(has_more(50, 120));
    assert!(!has_more(120, 120));
    assert!(!has_more(0, 0));
}

#[test]
fn meta_label_joins_kind_date_and_pin() {
    let mut note = summary("a");
    assert_eq!(note_meta_label(&note), "fact · 2026-12-02");
    note.pinned = true;
    note.updated_at = None;
    assert_eq!(note_meta_label(&note), "fact · pinned");
}

#[test]
fn short_date_keeps_the_day() {
    assert_eq!(short_date(Some("2026-12-02T10:00:00Z")), Some("2026-12-02"));
    assert_eq!(short_date(Some("2026")), Some("2026"));
    assert_eq!(short_date(Some(" ")), None);
    assert_eq!(short_date(None), None);
}

#[test]
fn pending_suggested_for_the_brain_comes_first() {
    let notes = vec![
        pending("p_1", &["globex"]),
        pending("p_2", &[]),
        pending("p_3", &["acme", "globex"]),
    ];
    let brain = BrainName::new("acme").unwrap();
    let ordered: Vec<&str> = pending_for_brain(&notes, &brain)
        .into_iter()
        .map(|note| note.id.as_str())
        .collect();
    assert_eq!(ordered, vec!["p_3", "p_1", "p_2"]);
}

#[test]
fn kind_options_keep_an_unknown_current_kind() {
    assert_eq!(kind_options("fact"), EDITABLE_KINDS.to_vec());
    let options = kind_options("legacy");
    assert_eq!(options[0], "legacy");
    assert_eq!(options.len(), EDITABLE_KINDS.len() + 1);
}

#[test]
fn shared_write_destination_is_the_target_or_the_open_brain() {
    let current = BrainName::new("acme").unwrap();
    let globex = BrainName::new("globex").unwrap();
    assert_eq!(
        SharedWrite::MoveNote(globex.clone()).destination(&current),
        &globex
    );
    assert_eq!(SharedWrite::AddRule.destination(&current), &current);
    assert_eq!(
        SharedWrite::AssignPending("p_demo0001".to_owned()).destination(&current),
        &current
    );
}
