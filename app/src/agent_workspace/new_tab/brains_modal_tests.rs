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
fn options_list_known_brains_then_unlisted_defaults() {
    let options = brain_options(
        &[known("acme"), known("globex")],
        &[brain("initech"), brain("acme")],
    );
    assert_eq!(
        options,
        vec![brain("acme"), brain("globex"), brain("initech")]
    );
}

#[test]
fn options_skip_invalid_brain_names() {
    let options = brain_options(&[known("acme"), known("not a brain/")], &[]);
    assert_eq!(options, vec![brain("acme")]);
}

#[test]
fn toggle_adds_brain_in_options_order() {
    let options = vec![brain("acme"), brain("globex"), brain("initech")];
    let selected = toggle_selection(&options, &[brain("initech")], &brain("acme"));
    assert_eq!(selected, vec![brain("acme"), brain("initech")]);
}

#[test]
fn toggle_removes_selected_brain() {
    let options = vec![brain("acme"), brain("globex")];
    let selected = toggle_selection(&options, &[brain("acme"), brain("globex")], &brain("acme"));
    assert_eq!(selected, vec![brain("globex")]);
}
