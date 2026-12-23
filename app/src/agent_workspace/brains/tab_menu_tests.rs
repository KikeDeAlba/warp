use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn known(name: &str) -> Brain {
    Brain {
        name: name.to_owned(),
        title: None,
        notes: 0,
        rules: 0,
        pending: 0,
        created_at: None,
        updated_at: None,
        shared: false,
    }
}

#[test]
fn menu_checks_loaded_brains_and_keeps_unknown_loaded_ones() {
    let entries = brain_menu_entries(
        &[known("acme"), known("globex")],
        &[brain("globex"), brain("initech")],
    );

    assert_eq!(
        entries,
        vec![
            BrainMenuEntry {
                brain: brain("acme"),
                loaded: false
            },
            BrainMenuEntry {
                brain: brain("globex"),
                loaded: true
            },
            BrainMenuEntry {
                brain: brain("initech"),
                loaded: true
            },
        ]
    );
}

#[test]
fn indicator_is_empty_without_brains() {
    assert_eq!(indicator_label(&[]), None);
}

#[test]
fn indicator_names_first_brain_and_counts_the_rest() {
    assert_eq!(indicator_label(&[brain("acme")]), Some("acme".to_owned()));
    assert_eq!(
        indicator_label(&[brain("acme"), brain("globex"), brain("initech")]),
        Some("acme +2".to_owned())
    );
}
