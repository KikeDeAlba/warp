use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn create_args_include_trimmed_title() {
    assert_eq!(
        create_args(&brain("acme"), Some(" Acme Corp ")),
        vec!["brain", "create", "acme", "--title", "Acme Corp"]
    );
}

#[test]
fn create_args_skip_blank_title() {
    assert_eq!(
        create_args(&brain("acme"), Some("  ")),
        vec!["brain", "create", "acme"]
    );
}

#[test]
fn rm_args_add_force_only_when_requested() {
    assert_eq!(rm_args(&brain("acme"), false), vec!["brain", "rm", "acme"]);
    assert_eq!(
        rm_args(&brain("acme"), true),
        vec!["brain", "rm", "acme", "--force"]
    );
}

#[test]
fn rename_and_merge_args_keep_argument_order() {
    assert_eq!(
        rename_args(&brain("globex"), &brain("globex2")),
        vec!["brain", "rename", "globex", "globex2"]
    );
    assert_eq!(
        merge_args(&brain("globex"), &brain("acme")),
        vec!["brain", "merge", "globex", "acme"]
    );
}
