use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn account_line_only_when_the_tab_has_an_account() {
    assert_eq!(account_label(None), None);
    let acme = AccountName::new("acme").unwrap();
    assert_eq!(account_label(Some(&acme)), Some("Account: acme".to_owned()));
}

#[test]
fn submenu_subtitle_summarizes_loaded_brains() {
    assert_eq!(brains_submenu_subtitle(&[]), NO_MEMORY_SUBTITLE);
    assert_eq!(
        brains_submenu_subtitle(&[brain("acme"), brain("globex")]),
        "acme +1"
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
