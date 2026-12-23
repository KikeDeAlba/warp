use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn note() -> Note {
    Note {
        id: "n_1".to_owned(),
        project: "acme".to_owned(),
        kind: "fact".to_owned(),
        title: "Deploy window".to_owned(),
        body: "Fridays are frozen".to_owned(),
        source: "user".to_owned(),
        pinned: false,
        until: None,
        created_at: None,
        updated_at: None,
        neighbors: Vec::new(),
    }
}

#[test]
fn ls_args_page_and_skip_blank_query() {
    assert_eq!(
        ls_args(&brain("acme"), "  ", 0, PAGE_SIZE),
        vec!["ls", "--brain=acme", "--limit=50", "--offset=0"]
    );
    assert_eq!(
        ls_args(&brain("acme"), " -deploy win ", 50, PAGE_SIZE),
        vec![
            "ls",
            "--brain=acme",
            "--limit=50",
            "--offset=50",
            "--query=-deploy win"
        ]
    );
}

#[test]
fn show_never_counts_a_hit() {
    assert_eq!(show_args("n_1").unwrap(), vec!["show", "n_1", "--no-hit"]);
    assert_eq!(show_args("--all"), None);
}

#[test]
fn diff_keeps_only_changed_fields() {
    let unchanged = NoteEdit::diff(
        &note(),
        " Deploy window ",
        "fact",
        false,
        "Fridays are frozen",
    );
    assert!(unchanged.is_empty());
    assert_eq!(edit_args("n_1", &unchanged), None);

    let edit = NoteEdit::diff(
        &note(),
        "Deploy windows",
        "decision",
        true,
        "Fridays\nare frozen",
    );
    assert_eq!(
        edit,
        NoteEdit {
            title: Some("Deploy windows".to_owned()),
            body: Some("Fridays\nare frozen".to_owned()),
            kind: Some("decision".to_owned()),
            pinned: Some(true),
        }
    );
    assert_eq!(
        edit_args("n_1", &edit).unwrap(),
        vec![
            "edit",
            "n_1",
            "--title=Deploy windows",
            "--body-stdin",
            "--kind=decision",
            "--pin"
        ]
    );
}

#[test]
fn diff_ignores_blank_title_and_body() {
    let edit = NoteEdit::diff(&note(), "  ", "fact", false, "\n ");
    assert!(edit.is_empty());
    let unpin = NoteEdit {
        pinned: Some(false),
        ..Default::default()
    };
    assert_eq!(
        edit_args("n_1", &unpin).unwrap(),
        vec!["edit", "n_1", "--unpin"]
    );
}

#[test]
fn move_and_forget_args_validate_id() {
    assert_eq!(
        move_args("n_1", &brain("globex")).unwrap(),
        vec!["move", "n_1", "--brain=globex"]
    );
    assert_eq!(forget_args("n_1").unwrap(), vec!["forget", "n_1"]);
    assert_eq!(forget_args("-x"), None);
    assert_eq!(move_args("a b", &brain("globex")), None);
}

#[test]
fn note_page_uses_meta_total_or_falls_back() {
    let rows = vec![NoteSummary {
        id: "n_1".to_owned(),
        title: "Deploy window".to_owned(),
        kind: "fact".to_owned(),
        pinned: false,
        until: None,
        created_at: None,
        updated_at: None,
    }];
    let page = note_page(
        rows.clone(),
        Some(serde_json::json!({"count": 1, "total": 120, "offset": 50})),
        50,
    );
    assert_eq!((page.total, page.offset), (120, 50));
    let page = note_page(rows, None, 50);
    assert_eq!((page.total, page.offset), (51, 50));
}

#[cfg(unix)]
#[test]
fn edit_sends_the_body_on_stdin_to_gaze() {
    use std::os::unix::fs::PermissionsExt as _;

    use super::super::runner::{DEFAULT_TIMEOUT, RunRequest, run_json_parts};

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("gaze");
    std::fs::write(
        &program,
        r#"#!/bin/sh
[ "$1 $2 $3 $4" = "edit n_1 --body-stdin --json" ] || exit 9
body=$(cat)
printf '{"ok":true,"command":"edit","schemaVersion":1,"data":{"id":"n_1","project":"acme","kind":"fact","title":"Deploy window","body":"%s"}}' "$body"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

    let edit = NoteEdit {
        body: Some("Thursdays are frozen".to_owned()),
        ..Default::default()
    };
    let (edited, _): (Note, _) = warpui::r#async::block_on(run_json_parts(RunRequest {
        program,
        args: edit_args("n_1", &edit).unwrap(),
        path_env: None,
        timeout: DEFAULT_TIMEOUT,
        stdin: edit.body.clone(),
    }))
    .unwrap();
    assert_eq!(edited.body, "Thursdays are frozen");
}

#[test]
fn clearing_title_or_body_is_reported() {
    let note = note();
    assert!(NoteEdit::cleared_fields(&note, &note.title, &note.body).is_empty());
    assert_eq!(
        NoteEdit::cleared_fields(&note, "  ", &note.body),
        vec!["title"]
    );
    assert_eq!(
        NoteEdit::cleared_fields(&note, "", "\n"),
        vec!["title", "body"]
    );
}

#[test]
fn edited_note_keeps_previous_neighbors_when_none_come_back() {
    let mut previous = note();
    previous.neighbors = vec![crate::agent_workspace::gaze::types::NoteNeighbor {
        id: "n_demo0002".to_owned(),
        title: "Acme deploy".to_owned(),
        kind: "fact".to_owned(),
        edge_kind: "related".to_owned(),
    }];
    let mut edited = previous.clone();
    edited.neighbors.clear();
    edited.title = "Renamed".to_owned();
    let merged = keep_neighbors(&previous, edited);
    assert_eq!(merged.neighbors, previous.neighbors);
    assert_eq!(merged.title, "Renamed");
}
