use super::*;

const SKILL: &str = "---
name: demo
description: Demo skill
---

# Demo

Shared text.

::: agent codex opencode
Only for codex and opencode.
:::

::: agent !gemini
Everyone but gemini.
:::
";

const COMMAND: &str = "---
description: Start the demo
allowed-tools: Bash(demo:*)
---

Run demo with $ARGUMENTS.
";

#[test]
fn agent_blocks_render_per_agent() {
    let codex = render_for_agent(SKILL, RenderAgent::Codex);
    assert!(codex.contains("Only for codex"));
    assert!(codex.contains("Everyone but gemini"));

    let gemini = render_for_agent(SKILL, RenderAgent::Gemini);
    assert!(!gemini.contains("Only for codex"));
    assert!(!gemini.contains("Everyone but gemini"));
    assert!(!gemini.contains(":::"));

    let claude = render_for_agent(SKILL, RenderAgent::Claude);
    assert!(!claude.contains("Only for codex"));
    assert!(claude.contains("Everyone but gemini"));
}

#[test]
fn frontmatter_attributes_keep_their_raw_value() {
    let parsed = parse_frontmatter(COMMAND);
    assert_eq!(
        parsed.attributes.get("allowed-tools").map(String::as_str),
        Some("Bash(demo:*)")
    );
    assert_eq!(parsed.body, "\nRun demo with $ARGUMENTS.\n");
}

#[test]
fn positive_targets_include_only_listed() {
    let source = "a\n::: agent claude\nonly claude\n:::\nb";
    assert_eq!(
        render_for_agent(source, RenderAgent::Claude),
        "a\nonly claude\nb"
    );
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "a\nb");
}

#[test]
fn negated_only_excludes_listed() {
    let source = "::: agent !codex\nnot codex\n:::\n";
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "");
    assert_eq!(
        render_for_agent(source, RenderAgent::OpenCode),
        "not codex\n"
    );
}

#[test]
fn mixed_negation_wins() {
    let source = "::: agent claude !claude codex\nx\n:::";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "");
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "x");
    assert_eq!(render_for_agent(source, RenderAgent::Gemini), "");
}

#[test]
fn comma_and_space_separated_targets() {
    let source = "::: agent claude,codex  opencode\nx\n:::";
    for agent in [
        RenderAgent::Claude,
        RenderAgent::Codex,
        RenderAgent::OpenCode,
    ] {
        assert_eq!(render_for_agent(source, agent), "x");
    }
    assert_eq!(render_for_agent(source, RenderAgent::Gemini), "");
}

#[test]
fn case_insensitive_names() {
    let source = "::: agent Claude\nx\n:::";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "x");
}

#[test]
fn unclosed_block_runs_to_eof() {
    let source = "a\n::: agent codex\nb\nc";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "a");
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "a\nb\nc");
}

#[test]
fn stray_closer_is_text() {
    let source = "a\n:::\nb";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "a\n:::\nb");
}

#[test]
fn nested_opener_is_literal() {
    let source = "::: agent claude\n::: agent codex\ninner\n:::\nafter";
    assert_eq!(
        render_for_agent(source, RenderAgent::Claude),
        "::: agent codex\ninner\nafter"
    );
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "after");
}

#[test]
fn collapses_three_or_more_newlines() {
    let source = "a\n\n::: agent codex\nb\n:::\n\nc\n\n\n\nd";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "a\n\nc\n\nd");
}

#[test]
fn antigravity_renders_as_gemini() {
    let source = "::: agent antigravity\nagy only\n:::\n::: agent gemini\ngemini only\n:::";
    let rendered = render_for_agent(source, RenderAgent::Gemini);
    assert_eq!(rendered, "agy only\ngemini only");
    let subagent = render_for_agent(source, RenderAgent::Antigravity);
    assert_eq!(subagent, "agy only");
}

#[test]
fn frontmatter_inside_block_is_rendered_first() {
    let source = "---\nname: demo\n::: agent codex\nmodel: gpt-demo\n:::\n::: agent claude\nmodel: sonnet\n:::\n---\nbody\n";
    let claude = parse_frontmatter(&render_for_agent(source, RenderAgent::Claude));
    assert_eq!(
        claude.attributes.get("model").map(String::as_str),
        Some("sonnet")
    );
    let codex = parse_frontmatter(&render_for_agent(source, RenderAgent::Codex));
    assert_eq!(
        codex.attributes.get("model").map(String::as_str),
        Some("gpt-demo")
    );
    assert_eq!(codex.body, "body\n");
}

#[test]
fn crlf_input_is_accepted() {
    let source = "a\r\n::: agent codex\r\nb\r\n:::\r\nc\r\n";
    assert_eq!(render_for_agent(source, RenderAgent::Claude), "a\nc\n");
    assert_eq!(render_for_agent(source, RenderAgent::Codex), "a\nb\nc\n");
    assert!(has_agent_blocks(source));
}

#[test]
fn has_agent_blocks_detects_openers_only() {
    assert!(has_agent_blocks(SKILL));
    assert!(!has_agent_blocks("plain\n:::\ntext"));
}

#[test]
fn frontmatter_requires_a_closing_fence() {
    let parsed = parse_frontmatter("---\nname: demo\nno fence");
    assert!(parsed.attributes.is_empty());
    assert_eq!(parsed.body, "---\nname: demo\nno fence");
    let plain = parse_frontmatter("# Title\n");
    assert!(plain.attributes.is_empty());
    assert_eq!(plain.body, "# Title\n");
}

#[test]
fn frontmatter_strips_quotes() {
    let parsed = parse_frontmatter("---\ndescription: \"Reviews: diffs\"\nname: 'demo'\n---\n");
    assert_eq!(
        parsed.attributes.get("description").map(String::as_str),
        Some("Reviews: diffs")
    );
    assert_eq!(
        parsed.attributes.get("name").map(String::as_str),
        Some("demo")
    );
}

#[test]
fn substitutes_the_parallel_subagents_placeholder() {
    assert_eq!(
        substitute_placeholders(
            "At most {{max_parallel_subagents}} agents; {{max_parallel_subagents}} max.",
            3
        ),
        "At most 3 agents; 3 max."
    );
    assert_eq!(
        substitute_placeholders("no placeholder", 3),
        "no placeholder"
    );
}
