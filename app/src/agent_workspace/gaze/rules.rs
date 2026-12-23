use futures::FutureExt as _;
use futures::future::BoxFuture;
use warpui::AppContext;

use super::notes::{invalid_id, is_valid_note_id};
use super::types::{NoteRemoval, Rule, RuleAddition};
use super::{GazeClient, GazeError};
use crate::agent_workspace::ids::BrainName;

pub fn ls_args(brain: &BrainName) -> Vec<String> {
    vec![
        "rule".to_owned(),
        "ls".to_owned(),
        format!("--brain={brain}"),
    ]
}

pub fn add_args(brain: &BrainName) -> Vec<String> {
    vec![
        "rule".to_owned(),
        "add".to_owned(),
        "-".to_owned(),
        format!("--brain={brain}"),
    ]
}

pub fn rm_args(id: &str) -> Option<Vec<String>> {
    is_valid_note_id(id).then(|| vec!["rule".to_owned(), "rm".to_owned(), id.to_owned()])
}

pub fn rule_ls(
    client: &GazeClient,
    brain: &BrainName,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Vec<Rule>, GazeError>> {
    client.run(ls_args(brain), ctx)
}

pub fn rule_add(
    client: &GazeClient,
    brain: &BrainName,
    text: &str,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<RuleAddition, GazeError>> {
    let text = text.trim();
    if text.is_empty() {
        let error = GazeError::Api {
            code: super::types::error_codes::USAGE.to_owned(),
            message: "The rule is empty".to_owned(),
        };
        return Box::pin(futures::future::ready(Err(error)));
    }
    client
        .run_parts::<RuleAddition>(add_args(brain), Some(text.to_owned()), ctx)
        .map(|result| result.map(|(addition, _)| addition))
        .boxed()
}

pub fn rule_rm(
    client: &GazeClient,
    id: &str,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<NoteRemoval, GazeError>> {
    match rm_args(id) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
