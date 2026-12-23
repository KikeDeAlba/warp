use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn suggested_brains_come_first_without_duplicates() {
    let options = picker_options(
        &[brain("acme"), brain("globex"), brain("initech")],
        &[brain("globex")],
        None,
    );

    assert_eq!(
        options,
        vec![
            (brain("globex"), true),
            (brain("acme"), false),
            (brain("initech"), false)
        ]
    );
}

#[test]
fn merge_never_offers_the_source_brain() {
    let options = picker_options(&[brain("acme"), brain("globex")], &[], Some(&brain("acme")));

    assert_eq!(options, vec![(brain("globex"), false)]);
}

#[test]
fn shared_or_unknown_destination_needs_consent_before_picking() {
    assert_eq!(pick_share(Sharing::Private, false), Some(false));
    assert_eq!(pick_share(Sharing::Private, true), Some(false));
    assert_eq!(pick_share(Sharing::Shared, false), None);
    assert_eq!(pick_share(Sharing::Shared, true), Some(true));
    assert_eq!(pick_share(Sharing::Unknown, false), None);
    assert_eq!(pick_share(Sharing::Unknown, true), Some(true));
}
