use super::*;

fn inputs<'a>(tools: &'a ToolSelection, max_turns: &'a str) -> FormInputs<'a> {
    FormInputs {
        name: " reviewer ",
        description: "Reviews the diff.",
        model: " ",
        effort: Some("high"),
        tools,
        max_turns,
        body: "Review it.\n",
    }
}

#[test]
fn tool_selection_splits_known_and_other_tools() {
    assert!(tool_selection(None).all);
    let tools = vec![
        "Read".to_owned(),
        "mcp__acme__search".to_owned(),
        "Bash".to_owned(),
        "Custom".to_owned(),
    ];
    let selection = tool_selection(Some(&tools));
    assert!(!selection.all);
    assert_eq!(selection.known, vec!["Read".to_owned(), "Bash".to_owned()]);
    assert_eq!(selection.other, "mcp__acme__search, Custom");
}

#[test]
fn build_form_orders_known_tools_and_keeps_others() {
    let tools = ToolSelection {
        all: false,
        known: vec!["Bash".to_owned(), "Read".to_owned()],
        other: "mcp__acme__search, Read".to_owned(),
    };
    let form = build_form(inputs(&tools, "12")).unwrap();
    assert_eq!(form.name, "reviewer");
    assert_eq!(form.model, None);
    assert_eq!(form.effort.as_deref(), Some("high"));
    assert_eq!(form.max_turns, Some(12));
    assert_eq!(
        form.tools,
        Some(vec![
            "Read".to_owned(),
            "Bash".to_owned(),
            "mcp__acme__search".to_owned()
        ])
    );
    assert!(form.validate().is_empty());
}

#[test]
fn build_form_with_all_tools_and_no_turn_limit() {
    let tools = ToolSelection {
        all: true,
        known: vec!["Read".to_owned()],
        other: "Ignored".to_owned(),
    };
    let form = build_form(inputs(&tools, " ")).unwrap();
    assert_eq!(form.tools, None);
    assert_eq!(form.max_turns, None);
}

#[test]
fn build_form_rejects_non_numeric_turns() {
    let tools = tool_selection(None);
    assert_eq!(
        build_form(inputs(&tools, "ten")).unwrap_err(),
        "Max turns must be a whole number"
    );
}

#[test]
fn round_trip_through_the_form_inputs_keeps_the_source() {
    let source = SubagentForm {
        name: "reviewer".to_owned(),
        description: "Reviews the diff.".to_owned(),
        tools: Some(vec!["Read".to_owned(), "mcp__acme__search".to_owned()]),
        model: Some("sonnet".to_owned()),
        effort: None,
        max_turns: Some(30),
        body: "Review it.\n".to_owned(),
    };
    let selection = tool_selection(source.tools.as_deref());
    let rebuilt = build_form(FormInputs {
        name: &source.name,
        description: &source.description,
        model: source.model.as_deref().unwrap_or_default(),
        effort: source.effort.as_deref(),
        tools: &selection,
        max_turns: "30",
        body: &source.body,
    })
    .unwrap();
    assert_eq!(rebuilt, source);
    assert_eq!(rebuilt.to_markdown(), source.to_markdown());
}

#[test]
fn title_depends_on_editing() {
    assert_eq!(title(None), "New subagent");
    assert_eq!(title(Some(&PathBuf::from("/tmp/acme.md"))), "Edit subagent");
}
