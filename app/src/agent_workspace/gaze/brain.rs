//! `gaze brain …` commands.

use futures::future::BoxFuture;
use warpui::AppContext;

use super::types::{Brain, BrainMerge, BrainRemoval, BrainRename};
use super::{GazeClient, GazeError};
use crate::agent_workspace::ids::BrainName;

pub fn ls_args() -> Vec<String> {
    vec!["brain".to_owned(), "ls".to_owned()]
}

pub fn create_args(name: &BrainName, title: Option<&str>) -> Vec<String> {
    let mut args = vec!["brain".to_owned(), "create".to_owned(), name.to_string()];
    if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
        args.push("--title".to_owned());
        args.push(title.to_owned());
    }
    args
}

pub fn rename_args(from: &BrainName, to: &BrainName) -> Vec<String> {
    vec![
        "brain".to_owned(),
        "rename".to_owned(),
        from.to_string(),
        to.to_string(),
    ]
}

pub fn rename_args_sharing(from: &BrainName, to: &BrainName, share: bool) -> Vec<String> {
    let mut args = rename_args(from, to);
    if share {
        args.push("--share".to_owned());
    }
    args
}

pub fn rm_args(name: &BrainName, force: bool) -> Vec<String> {
    let mut args = vec!["brain".to_owned(), "rm".to_owned(), name.to_string()];
    if force {
        args.push("--force".to_owned());
    }
    args
}

pub fn merge_args(from: &BrainName, into: &BrainName) -> Vec<String> {
    vec![
        "brain".to_owned(),
        "merge".to_owned(),
        from.to_string(),
        into.to_string(),
    ]
}

pub fn merge_args_sharing(from: &BrainName, into: &BrainName, share: bool) -> Vec<String> {
    let mut args = merge_args(from, into);
    if share {
        args.push("--share".to_owned());
    }
    args
}

pub fn brain_ls(
    client: &GazeClient,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Vec<Brain>, GazeError>> {
    client.run(ls_args(), ctx)
}

pub fn brain_create(
    client: &GazeClient,
    name: &BrainName,
    title: Option<&str>,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Brain, GazeError>> {
    client.run(create_args(name, title), ctx)
}

pub fn brain_rename(
    client: &GazeClient,
    from: &BrainName,
    to: &BrainName,
    share: bool,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<BrainRename, GazeError>> {
    client.run(rename_args_sharing(from, to, share), ctx)
}

pub fn brain_rm(
    client: &GazeClient,
    name: &BrainName,
    force: bool,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<BrainRemoval, GazeError>> {
    client.run(rm_args(name, force), ctx)
}

pub fn brain_merge(
    client: &GazeClient,
    from: &BrainName,
    into: &BrainName,
    share: bool,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<BrainMerge, GazeError>> {
    client.run(merge_args_sharing(from, into, share), ctx)
}

pub type MergeOutcome = (BrainName, Result<BrainMerge, GazeError>);

pub async fn run_merges_in_order(
    merges: Vec<(BrainName, BoxFuture<'static, Result<BrainMerge, GazeError>>)>,
) -> Vec<MergeOutcome> {
    let mut outcomes = Vec::with_capacity(merges.len());
    for (from, merge) in merges {
        outcomes.push((from, merge.await));
    }
    outcomes
}

pub fn brain_merge_many(
    client: &GazeClient,
    sources: &[BrainName],
    into: &BrainName,
    share: bool,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Vec<MergeOutcome>> {
    let merges = sources
        .iter()
        .filter(|from| *from != into)
        .map(|from| {
            let merge = client.run(merge_args_sharing(from, into, share), ctx);
            (from.clone(), merge)
        })
        .collect();
    Box::pin(run_merges_in_order(merges))
}

#[cfg(test)]
#[path = "brain_tests.rs"]
mod tests;
