use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::{fs, io};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent_workspace::fs_util::{
    PRIVATE_FILE_MODE, ensure_private_dir, is_atomic_temp_file, write_atomic,
};
use crate::agent_workspace::ids::{BrainName, SessionId};

/// The only brains file version Warp writes and accepts.
pub const SESSION_FILE_VERSION: u32 = 1;

const SESSION_FILE_EXTENSION: &str = "json";

/// Contents of `brain_sessions/<uuid>.json`, read by gaze through `GAZE_BRAINS_FILE`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFile {
    pub version: u32,
    pub brains: Vec<String>,
    pub updated_at: String,
}

/// Result of reading a pane's brains file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionFileRead {
    Missing,
    Valid(Vec<BrainName>),
    Invalid,
}

pub fn encode(brains: &[BrainName], updated_at: DateTime<Utc>) -> Vec<u8> {
    let file = SessionFile {
        version: SESSION_FILE_VERSION,
        brains: brains
            .iter()
            .map(|brain| brain.as_str().to_owned())
            .collect(),
        updated_at: updated_at.to_rfc3339_opts(SecondsFormat::Secs, true),
    };
    let mut bytes = serde_json::to_vec(&file).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// Parses a brains file. Unknown versions and malformed JSON are invalid; invalid brain names
/// are dropped and duplicates collapsed, keeping order.
pub fn parse(bytes: &[u8]) -> Option<Vec<BrainName>> {
    let file: SessionFile = serde_json::from_slice(bytes).ok()?;
    if file.version != SESSION_FILE_VERSION {
        return None;
    }
    let mut brains: Vec<BrainName> = Vec::with_capacity(file.brains.len());
    for name in file.brains {
        match BrainName::new(name) {
            Ok(brain) if !brains.contains(&brain) => brains.push(brain),
            Ok(_) => {}
            Err(_) => log::warn!("Ignoring invalid brain name in a brains session file"),
        }
    }
    Some(brains)
}

pub fn read(path: &Path) -> SessionFileRead {
    match fs::read(path) {
        Ok(bytes) => match parse(&bytes) {
            Some(brains) => SessionFileRead::Valid(brains),
            None => SessionFileRead::Invalid,
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => SessionFileRead::Missing,
        Err(_) => SessionFileRead::Invalid,
    }
}

pub fn session_file_path(dir: &Path, session: SessionId) -> PathBuf {
    dir.join(format!("{session}.{SESSION_FILE_EXTENSION}"))
}

/// Deletes brains files of sessions not in `keep` and leftover temporary files. Files whose
/// name is not a session id are left alone. Returns how many files were removed.
pub fn collect_garbage(dir: &Path, keep: &HashSet<SessionId>) -> io::Result<usize> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let stale = if is_atomic_temp_file(file_name) {
            true
        } else {
            session_id_of_file(file_name).is_some_and(|session| !keep.contains(&session))
        };
        if stale && fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn session_id_of_file(file_name: &str) -> Option<SessionId> {
    let stem = file_name.strip_suffix(&format!(".{SESSION_FILE_EXTENSION}"))?;
    Uuid::parse_str(stem).ok().map(SessionId)
}

enum WriterRequest {
    Write(SessionId, Vec<BrainName>),
    Delete(SessionId),
    CollectGarbage(HashSet<SessionId>),
    Flush(mpsc::Sender<()>),
}

/// Applies brains file writes, deletes and garbage collection on one background thread, in the
/// order they were requested, so a later request always wins.
pub struct SessionFileWriter {
    sender: mpsc::Sender<WriterRequest>,
}

impl SessionFileWriter {
    pub fn spawn(dir: PathBuf) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("brain-session-writer".to_owned())
            .spawn(move || run_writer(&dir, receiver))?;
        Ok(Self { sender })
    }

    pub fn write(&self, session: SessionId, brains: Vec<BrainName>) {
        self.send(WriterRequest::Write(session, brains));
    }

    pub fn delete(&self, session: SessionId) {
        self.send(WriterRequest::Delete(session));
    }

    pub fn collect_garbage(&self, keep: HashSet<SessionId>) {
        self.send(WriterRequest::CollectGarbage(keep));
    }

    /// Blocks until every request sent before this call has been applied.
    pub fn flush(&self) {
        let (done_sender, done_receiver) = mpsc::channel();
        self.send(WriterRequest::Flush(done_sender));
        let _ = done_receiver.recv();
    }

    fn send(&self, request: WriterRequest) {
        if self.sender.send(request).is_err() {
            log::warn!("Brains session writer thread is gone");
        }
    }
}

fn run_writer(dir: &Path, receiver: mpsc::Receiver<WriterRequest>) {
    for request in receiver {
        match request {
            WriterRequest::Write(session, brains) => {
                let result = ensure_private_dir(dir).and_then(|()| {
                    write_atomic(
                        &session_file_path(dir, session),
                        &encode(&brains, Utc::now()),
                        PRIVATE_FILE_MODE,
                    )
                });
                if let Err(err) = result {
                    log::warn!("Failed to write a brains session file: {err}");
                }
            }
            WriterRequest::Delete(session) => {
                match fs::remove_file(session_file_path(dir, session)) {
                    Ok(()) => {}
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => log::warn!("Failed to delete a brains session file: {err}"),
                }
            }
            WriterRequest::CollectGarbage(keep) => match collect_garbage(dir, &keep) {
                Ok(0) => {}
                Ok(removed) => log::info!("Removed {removed} stale brains session files"),
                Err(err) => log::warn!("Failed to clean up brains session files: {err}"),
            },
            WriterRequest::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
#[path = "session_file_tests.rs"]
mod tests;
