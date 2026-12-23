use super::*;
use crate::agent_workspace::gaze::types::PendingSource;

fn brain(notes: u64, rules: u64, pending: u64) -> Brain {
    Brain {
        name: "acme".to_owned(),
        title: Some("Acme".to_owned()),
        notes,
        rules,
        pending,
        created_at: None,
        updated_at: None,
        shared: false,
    }
}

fn note(source: Option<PendingSource>) -> PendingNote {
    PendingNote {
        id: "p_7k2m9x".to_owned(),
        kind: "decision".to_owned(),
        title: None,
        snippet: None,
        created_at: None,
        source,
        suggested_brains: Vec::new(),
    }
}

#[test]
fn summary_pluralizes_counts() {
    assert_eq!(
        brain_summary(&brain(128, 1, 0), 2),
        "128 notes · 1 rule · 0 pending · 2 tabs"
    );
    assert_eq!(
        brain_summary(&brain(1, 0, 3), 1),
        "1 note · 0 rules · 3 pending · 1 tab"
    );
}

#[test]
fn pending_source_joins_agent_and_cwd() {
    let source = PendingSource {
        agent: Some("claude".to_owned()),
        session_id: None,
        cwd: Some("/Users/demo/dev/acme".to_owned()),
    };

    assert_eq!(
        pending_source_label(&note(Some(source))),
        Some("claude · /Users/demo/dev/acme".to_owned())
    );
}

fn named(name: &str, title: Option<&str>) -> Brain {
    Brain {
        name: name.to_owned(),
        title: title.map(str::to_owned),
        ..brain(0, 0, 0)
    }
}

#[test]
fn filter_matches_name_and_title_words_without_case() {
    let brains = vec![
        named("acme-api", Some("Acme Payments API")),
        named("globex", Some("Globex Corp")),
        named("initech", None),
    ];
    let names = |query: &str| -> Vec<String> {
        filter_brains(&brains, query)
            .into_iter()
            .map(|brain| brain.name.clone())
            .collect()
    };
    assert_eq!(names(""), vec!["acme-api", "globex", "initech"]);
    assert_eq!(names("  "), vec!["acme-api", "globex", "initech"]);
    assert_eq!(names("PAY api"), vec!["acme-api"]);
    assert_eq!(names("corp"), vec!["globex"]);
    assert_eq!(names("tech"), vec!["initech"]);
    assert!(names("umbrella").is_empty());
}

fn counted(name: &str, notes: u64, rules: u64) -> Brain {
    Brain {
        name: name.to_owned(),
        ..brain(notes, rules, 0)
    }
}

fn name(value: &str) -> BrainName {
    BrainName::new(value).unwrap()
}

#[test]
fn merge_plan_skips_the_target_and_sums_sources() {
    let brains = vec![
        counted("acme", 10, 2),
        counted("globex", 4, 1),
        counted("initech", 1, 0),
    ];
    let plan = merge_plan(
        &brains,
        &[
            name("globex"),
            name("acme"),
            name("initech"),
            name("globex"),
        ],
        &name("acme"),
    );
    assert_eq!(plan.sources, vec![name("globex"), name("initech")]);
    assert_eq!((plan.notes, plan.rules), (5, 1));
    assert_eq!(
        merge_summary(&plan, &name("acme")),
        "5 notes · 1 rule will move to acme; globex, initech will be deleted."
    );
}

#[test]
fn merge_plan_into_an_unselected_brain_moves_every_selected_one() {
    let brains = vec![counted("acme", 10, 2), counted("globex", 4, 1)];
    let plan = merge_plan(&brains, &[name("acme"), name("globex")], &name("contoso"));
    assert_eq!(plan.sources, vec![name("acme"), name("globex")]);
    assert_eq!((plan.notes, plan.rules), (14, 3));
}

#[test]
fn merge_report_lists_failures() {
    let all_ok = vec![(name("globex"), Ok(4)), (name("initech"), Ok(1))];
    assert_eq!(
        merge_report(&all_ok, &name("acme")),
        ("Merged 2 of 2 brains into acme".to_owned(), true)
    );
    let partial = vec![
        (name("globex"), Ok(4)),
        (name("initech"), Err("is shared".to_owned())),
    ];
    assert_eq!(
        merge_report(&partial, &name("acme")),
        (
            "Merged 1 of 2 brains into acme; failed: initech".to_owned(),
            false
        )
    );
}

#[test]
fn shared_target_requires_the_share_box() {
    let mut status = GazeStatus::default();
    status.p2p.projects = vec!["acme".to_owned()];
    let loaded = StatusState::Loaded(status);
    assert!(is_shared_brain(&[], &loaded, &name("acme")));
    assert!(!is_shared_brain(&[], &loaded, &name("globex")));
    assert!(!is_shared_brain(
        &[],
        &StatusState::Unsupported,
        &name("acme")
    ));

    let listed = vec![Brain {
        shared: true,
        ..counted("initech", 1, 0)
    }];
    assert!(is_shared_brain(
        &listed,
        &StatusState::Unknown,
        &name("initech")
    ));
    assert!(!is_shared_brain(
        &listed,
        &StatusState::Unknown,
        &name("acme")
    ));

    assert!(!merge_allowed(true, false));
    assert!(merge_allowed(true, true));
    assert!(merge_allowed(false, false));
}

#[test]
fn count_label_reads_n_of_m() {
    assert_eq!(count_label(3, 40), "3 of 40");
}

#[test]
fn pending_source_is_empty_without_details() {
    assert_eq!(
        pending_source_label(&note(Some(PendingSource::default()))),
        None
    );
    assert_eq!(pending_source_label(&note(None)), None);
}
