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
