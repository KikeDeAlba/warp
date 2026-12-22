use uuid::Uuid;

use super::*;

#[test]
fn ls_args_add_session_and_limit() {
    let session = SessionId(Uuid::parse_str("3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b").unwrap());

    assert_eq!(
        ls_args(Some(session), Some(20)),
        vec![
            "pending",
            "ls",
            "--session",
            "3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b",
            "--limit",
            "20"
        ]
    );
}

#[test]
fn assign_args_reject_ids_that_look_like_flags() {
    let brain = BrainName::new("acme").unwrap();

    assert_eq!(assign_args("--force", &brain), None);
    assert_eq!(
        assign_args("p_7k2m9x", &brain),
        Some(vec![
            "pending".to_owned(),
            "assign".to_owned(),
            "p_7k2m9x".to_owned(),
            "acme".to_owned()
        ])
    );
}

#[test]
fn discard_args_reject_empty_id() {
    assert_eq!(discard_args(""), None);
}
