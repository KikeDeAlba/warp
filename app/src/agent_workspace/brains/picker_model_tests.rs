use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn known(name: &str, title: Option<&str>) -> Brain {
    Brain {
        name: name.to_owned(),
        title: title.map(str::to_owned),
        notes: 2,
        rules: 1,
        pending: 0,
        created_at: None,
        updated_at: None,
        shared: false,
    }
}

fn catalog() -> Vec<Brain> {
    vec![
        known("acme", Some("Acme Corp")),
        known("globex", Some("Globex Platform")),
        known("initech", None),
        known("contoso", Some("Contoso Data")),
        known("demo", None),
    ]
}

fn names(state: &PickerState) -> Vec<String> {
    state
        .visible()
        .iter()
        .map(|brain| brain.name.to_string())
        .collect()
}

#[test]
fn tiles_list_known_brains_then_unlisted_selected_ones() {
    let mut shared = known("globex", Some("  "));
    shared.shared = true;
    let tiles = picker_brains(
        &[known("acme", Some("Acme Corp")), shared],
        &[brain("initech"), brain("acme")],
    );

    assert_eq!(
        tiles,
        vec![
            PickerBrain {
                name: brain("acme"),
                title: Some("Acme Corp".to_owned()),
                notes: 2,
                rules: 1,
                shared: false,
            },
            PickerBrain {
                name: brain("globex"),
                title: None,
                notes: 2,
                rules: 1,
                shared: true,
            },
            PickerBrain {
                name: brain("initech"),
                title: None,
                notes: 0,
                rules: 0,
                shared: false,
            },
        ]
    );
}

#[test]
fn tiles_skip_invalid_brain_names() {
    let tiles = picker_brains(&[known("acme", None), known("not a brain/", None)], &[]);
    assert_eq!(tiles.len(), 1);
}

#[test]
fn counts_label_uses_singular_and_plural() {
    assert_eq!(counts_label(1, 1), "1 note · 1 rule");
    assert_eq!(counts_label(0, 3), "0 notes · 3 rules");
}

#[test]
fn query_filters_by_name_or_title_case_insensitively() {
    let mut state = PickerState::new(&catalog(), &[]);
    assert_eq!(names(&state).len(), 5);

    state.set_query("PLAT");
    assert_eq!(names(&state), vec!["globex"]);

    state.set_query("co");
    assert_eq!(names(&state), vec!["acme", "contoso"]);

    state.set_query("  ");
    assert_eq!(names(&state).len(), 5);

    state.set_query("zzz");
    assert!(names(&state).is_empty());
}

#[test]
fn changing_the_query_returns_focus_to_search() {
    let mut state = PickerState::new(&catalog(), &[]);
    state.move_focus(FocusMove::Down, 3);
    assert_eq!(state.focus(), Some(0));

    state.set_query("gl");
    assert_eq!(state.focus(), None);
}

#[test]
fn toggle_appends_and_removes_keeping_load_order() {
    let mut state = PickerState::new(&catalog(), &[brain("initech")]);

    assert!(state.toggle(&brain("acme")));
    assert_eq!(state.selected(), &[brain("initech"), brain("acme")]);

    assert!(state.toggle(&brain("initech")));
    assert_eq!(state.selected(), &[brain("acme")]);

    assert!(!state.toggle(&brain("unknown")));
    assert_eq!(state.selected(), &[brain("acme")]);
}

#[test]
fn clear_reports_whether_anything_changed() {
    let mut state = PickerState::new(&catalog(), &[brain("acme"), brain("acme")]);
    assert_eq!(state.selected(), &[brain("acme")]);
    assert!(state.clear());
    assert!(state.selected().is_empty());
    assert!(!state.clear());
}

#[test]
fn unlisted_selected_brain_can_be_deselected() {
    let mut state = PickerState::new(&catalog(), &[brain("legacy")]);
    assert!(state.is_selected(&brain("legacy")));
    assert!(state.toggle(&brain("legacy")));
    assert!(state.selected().is_empty());
}

#[test]
fn toggle_focused_uses_the_focused_tile() {
    let mut state = PickerState::new(&catalog(), &[]);
    state.move_focus(FocusMove::Down, 3);
    state.move_focus(FocusMove::Right, 3);
    assert_eq!(state.focused_brain(), Some(brain("globex")));

    assert!(state.toggle_focused());
    assert_eq!(state.selected(), &[brain("globex")]);
}

#[test]
fn toggle_focused_from_search_needs_a_single_match() {
    let mut state = PickerState::new(&catalog(), &[]);
    assert!(!state.toggle_focused());

    state.set_query("initech");
    assert!(state.toggle_focused());
    assert_eq!(state.selected(), &[brain("initech")]);
}

#[test]
fn arrows_move_on_the_grid_and_leave_to_search() {
    let mut state = PickerState::new(&catalog(), &[]);

    assert_eq!(state.move_focus(FocusMove::Up, 3), None);
    assert_eq!(state.move_focus(FocusMove::Down, 3), Some(0));
    assert_eq!(state.move_focus(FocusMove::Right, 3), Some(1));
    assert_eq!(state.move_focus(FocusMove::Down, 3), Some(4));
    assert_eq!(state.move_focus(FocusMove::Down, 3), Some(4));
    assert_eq!(state.move_focus(FocusMove::Right, 3), Some(4));
    assert_eq!(state.move_focus(FocusMove::Up, 3), Some(1));
    assert_eq!(state.move_focus(FocusMove::Left, 3), Some(0));
    assert_eq!(state.move_focus(FocusMove::Left, 3), None);
}

#[test]
fn down_from_a_short_last_row_jumps_to_the_last_tile() {
    let mut state = PickerState::new(&catalog(), &[]);
    state.set_focus(Some(2));
    assert_eq!(state.move_focus(FocusMove::Down, 3), Some(4));
}

#[test]
fn focus_is_clamped_when_the_catalog_shrinks() {
    let mut state = PickerState::new(&catalog(), &[]);
    state.set_focus(Some(4));
    state.set_known(&catalog()[..2]);
    assert_eq!(state.focus(), Some(1));

    state.set_known(&[]);
    assert_eq!(state.focus(), None);
    assert_eq!(state.move_focus(FocusMove::Down, 3), None);
}

#[test]
fn enter_in_the_search_focuses_the_first_of_several_matches() {
    let known = vec![
        known("acme", None),
        known("acme-labs", None),
        known("globex", None),
    ];
    let mut state = PickerState::new(&known, &[]);
    assert_eq!(state.search_enter(), SearchEnter::Submit);

    state.set_query("acme");
    assert_eq!(state.search_enter(), SearchEnter::FocusFirst);

    state.set_focus(Some(0));
    assert_eq!(state.search_enter(), SearchEnter::Toggle);

    state.set_query("glo");
    assert_eq!(state.search_enter(), SearchEnter::Toggle);

    state.set_query("initech");
    assert_eq!(state.search_enter(), SearchEnter::Submit);
}
