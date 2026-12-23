use super::*;

#[test]
fn tab_order_wraps_around() {
    assert_eq!(CustomAgentField::Name.next(), CustomAgentField::Command);
    assert_eq!(CustomAgentField::AccountEnv.next(), CustomAgentField::Name);
    assert_eq!(
        CustomAgentField::Name.previous(),
        CustomAgentField::AccountEnv
    );
}

#[test]
fn title_depends_on_existing_id() {
    let mut draft = CustomAgentDraft::default();
    assert_eq!(title(&draft), "Add custom agent");
    draft.id = Some("globex-bot".to_owned());
    assert_eq!(title(&draft), "Edit custom agent");
}

#[test]
fn field_values_map_to_draft() {
    let draft = CustomAgentDraft {
        id: None,
        name: "Globex Bot".to_owned(),
        command: "globex-bot --tui".to_owned(),
        detect: "globex-bot".to_owned(),
        env: "MODE=fast".to_owned(),
        account_env: "GLOBEX_HOME={account_dir}/globex".to_owned(),
    };
    let values: Vec<&str> = CustomAgentField::ALL
        .into_iter()
        .map(|field| field_value(&draft, field))
        .collect();
    assert_eq!(
        values,
        vec![
            "Globex Bot",
            "globex-bot --tui",
            "globex-bot",
            "MODE=fast",
            "GLOBEX_HOME={account_dir}/globex"
        ]
    );
}

#[test]
fn environment_hint_warns_against_secrets() {
    assert!(
        CustomAgentField::Env
            .hint()
            .unwrap()
            .contains("don't put secrets here")
    );
}
