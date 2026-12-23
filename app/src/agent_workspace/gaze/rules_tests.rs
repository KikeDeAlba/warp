use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn rule_args_scope_to_the_brain() {
    assert_eq!(ls_args(&brain("acme")), vec!["rule", "ls", "--brain=acme"]);
    assert_eq!(
        add_args(&brain("acme")),
        vec!["rule", "add", "-", "--brain=acme"]
    );
}

#[test]
fn rm_args_validate_id() {
    assert_eq!(rm_args("r_1").unwrap(), vec!["rule", "rm", "r_1"]);
    assert_eq!(rm_args("--all"), None);
    assert_eq!(rm_args(""), None);
}
