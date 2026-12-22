//! `gaze pending …` commands.

use futures::future::BoxFuture;
use warpui::AppContext;

use super::types::{PendingAssignment, PendingDiscard, PendingNote};
use super::{GazeClient, GazeError};
use crate::agent_workspace::ids::{BrainName, SessionId};

/// Whether `id` can be passed to gaze as a positional argument.
pub fn is_valid_pending_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn ls_args(session: Option<SessionId>, limit: Option<usize>) -> Vec<String> {
    let mut args = vec!["pending".to_owned(), "ls".to_owned()];
    if let Some(session) = session {
        args.push("--session".to_owned());
        args.push(session.to_string());
    }
    if let Some(limit) = limit {
        args.push("--limit".to_owned());
        args.push(limit.to_string());
    }
    args
}

pub fn assign_args(id: &str, brain: &BrainName) -> Option<Vec<String>> {
    is_valid_pending_id(id).then(|| {
        vec![
            "pending".to_owned(),
            "assign".to_owned(),
            id.to_owned(),
            brain.to_string(),
        ]
    })
}

pub fn discard_args(id: &str) -> Option<Vec<String>> {
    is_valid_pending_id(id).then(|| vec!["pending".to_owned(), "discard".to_owned(), id.to_owned()])
}

pub fn pending_ls(
    client: &GazeClient,
    session: Option<SessionId>,
    limit: Option<usize>,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Vec<PendingNote>, GazeError>> {
    client.run(ls_args(session, limit), ctx)
}

pub fn pending_assign(
    client: &GazeClient,
    id: &str,
    brain: &BrainName,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<PendingAssignment, GazeError>> {
    match assign_args(id, brain) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

pub fn pending_discard(
    client: &GazeClient,
    id: &str,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<PendingDiscard, GazeError>> {
    match discard_args(id) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

fn invalid_id<T: Send + 'static>(id: &str) -> BoxFuture<'static, Result<T, GazeError>> {
    let error = GazeError::Api {
        code: "usage".to_owned(),
        message: format!("invalid pending note id {id:?}"),
    };
    Box::pin(futures::future::ready(Err(error)))
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
