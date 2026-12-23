use futures::FutureExt as _;
use futures::future::BoxFuture;
use warpui::AppContext;

use super::pending::is_valid_pending_id;
use super::types::{ListMeta, Note, NoteMove, NotePage, NoteRemoval, NoteSummary};
use super::{GazeClient, GazeError};
use crate::agent_workspace::ids::BrainName;

pub const PAGE_SIZE: usize = 50;

pub const EDITABLE_KINDS: &[&str] = &[
    "fact", "decision", "memory", "doc", "entry", "issue", "meeting",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteEdit {
    pub title: Option<String>,
    pub body: Option<String>,
    pub kind: Option<String>,
    pub pinned: Option<bool>,
}

impl NoteEdit {
    pub fn diff(note: &Note, title: &str, kind: &str, pinned: bool, body: &str) -> Self {
        let title = title.trim();
        Self {
            title: (!title.is_empty() && title != note.title).then(|| title.to_owned()),
            body: (!body.trim().is_empty() && body != note.body).then(|| body.to_owned()),
            kind: (!kind.is_empty() && kind != note.kind).then(|| kind.to_owned()),
            pinned: (pinned != note.pinned).then_some(pinned),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.body.is_none() && self.kind.is_none() && self.pinned.is_none()
    }

    pub fn cleared_fields(note: &Note, title: &str, body: &str) -> Vec<&'static str> {
        let mut cleared = Vec::new();
        if title.trim().is_empty() && !note.title.trim().is_empty() {
            cleared.push("title");
        }
        if body.trim().is_empty() && !note.body.trim().is_empty() {
            cleared.push("body");
        }
        cleared
    }
}

pub fn keep_neighbors(previous: &Note, mut edited: Note) -> Note {
    if edited.neighbors.is_empty() {
        edited.neighbors = previous.neighbors.clone();
    }
    edited
}

pub fn is_valid_note_id(id: &str) -> bool {
    is_valid_pending_id(id)
}

pub fn ls_args(brain: &BrainName, query: &str, offset: usize, limit: usize) -> Vec<String> {
    let mut args = vec![
        "ls".to_owned(),
        format!("--brain={brain}"),
        format!("--limit={limit}"),
        format!("--offset={offset}"),
    ];
    let query = query.trim();
    if !query.is_empty() {
        args.push(format!("--query={query}"));
    }
    args
}

pub fn show_args(id: &str) -> Option<Vec<String>> {
    is_valid_note_id(id).then(|| vec!["show".to_owned(), id.to_owned(), "--no-hit".to_owned()])
}

pub fn edit_args(id: &str, edit: &NoteEdit) -> Option<Vec<String>> {
    if !is_valid_note_id(id) || edit.is_empty() {
        return None;
    }
    let mut args = vec!["edit".to_owned(), id.to_owned()];
    if let Some(title) = &edit.title {
        args.push(format!("--title={title}"));
    }
    if edit.body.is_some() {
        args.push("--body-stdin".to_owned());
    }
    if let Some(kind) = &edit.kind {
        args.push(format!("--kind={kind}"));
    }
    match edit.pinned {
        Some(true) => args.push("--pin".to_owned()),
        Some(false) => args.push("--unpin".to_owned()),
        None => {}
    }
    Some(args)
}

pub fn move_args(id: &str, brain: &BrainName) -> Option<Vec<String>> {
    is_valid_note_id(id).then(|| vec!["move".to_owned(), id.to_owned(), format!("--brain={brain}")])
}

pub fn forget_args(id: &str) -> Option<Vec<String>> {
    is_valid_note_id(id).then(|| vec!["forget".to_owned(), id.to_owned()])
}

pub fn note_page(
    notes: Vec<NoteSummary>,
    meta: Option<serde_json::Value>,
    offset: usize,
) -> NotePage {
    let meta: Option<ListMeta> = meta.and_then(|meta| serde_json::from_value(meta).ok());
    match meta {
        Some(meta) => NotePage {
            total: meta.total.max(meta.offset + notes.len() as u64),
            offset: meta.offset,
            notes,
        },
        None => NotePage {
            total: (offset + notes.len()) as u64,
            offset: offset as u64,
            notes,
        },
    }
}

pub fn notes_ls(
    client: &GazeClient,
    brain: &BrainName,
    query: &str,
    offset: usize,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<NotePage, GazeError>> {
    client
        .run_parts::<Vec<NoteSummary>>(ls_args(brain, query, offset, PAGE_SIZE), None, ctx)
        .map(move |result| result.map(|(notes, meta)| note_page(notes, meta, offset)))
        .boxed()
}

pub fn note_show(
    client: &GazeClient,
    id: &str,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Note, GazeError>> {
    match show_args(id) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

pub fn note_edit(
    client: &GazeClient,
    id: &str,
    edit: NoteEdit,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<Note, GazeError>> {
    match edit_args(id, &edit) {
        Some(args) => client
            .run_parts::<Note>(args, edit.body, ctx)
            .map(|result| result.map(|(note, _)| note))
            .boxed(),
        None => invalid_id(id),
    }
}

pub fn note_move(
    client: &GazeClient,
    id: &str,
    brain: &BrainName,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<NoteMove, GazeError>> {
    match move_args(id, brain) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

pub fn note_forget(
    client: &GazeClient,
    id: &str,
    ctx: &mut AppContext,
) -> BoxFuture<'static, Result<NoteRemoval, GazeError>> {
    match forget_args(id) {
        Some(args) => client.run(args, ctx),
        None => invalid_id(id),
    }
}

pub(super) fn invalid_id<T: Send + 'static>(id: &str) -> BoxFuture<'static, Result<T, GazeError>> {
    let error = GazeError::Api {
        code: super::types::error_codes::USAGE.to_owned(),
        message: format!("invalid note id {id:?}"),
    };
    Box::pin(futures::future::ready(Err(error)))
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
