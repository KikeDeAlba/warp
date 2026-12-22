use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::agent_workspace::fs_util::write_atomic;

pub const MANIFEST_FILE: &str = "subagents_manifest.json";
const MANIFEST_VERSION: u32 = 1;
const FILE_MODE: u32 = 0o644;

/// Files Warp wrote for subagents, with the hash of what it wrote. Only these files are ever
/// replaced or deleted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    #[serde(default)]
    pub files: BTreeMap<PathBuf, String>,
    /// Hash of the last Antigravity plugin installed with `agy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antigravity_hash: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnedWrite {
    Written,
    Unchanged,
    /// The file exists, differs and was not written by Warp.
    Unmanaged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaleRemoval {
    Deleted,
    /// Edited by the user after Warp wrote it; kept and forgotten.
    KeptModified,
    AlreadyGone,
    Failed(String),
}

pub fn content_hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

impl Manifest {
    /// Reads the manifest; a missing or unreadable one is empty.
    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Manifest>(&bytes) {
                Ok(manifest) if manifest.version == MANIFEST_VERSION => manifest,
                Ok(_) | Err(_) => {
                    log::warn!("Ignoring an unreadable agent workspace subagents manifest");
                    Self::empty()
                }
            },
            Err(_) => Self::empty(),
        }
    }

    pub fn empty() -> Self {
        Self {
            version: MANIFEST_VERSION,
            ..Self::default()
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        write_atomic(path, &json, FILE_MODE)
    }

    /// Writes `content` to `path` when the file is absent, owned by Warp or already identical.
    pub fn write_owned(&mut self, path: &Path, content: &str) -> io::Result<OwnedWrite> {
        let existing = match fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        let hash = content_hash(content.as_bytes());
        match existing {
            Some(bytes) if bytes == content.as_bytes() => {
                self.files.insert(path.to_path_buf(), hash);
                Ok(OwnedWrite::Unchanged)
            }
            Some(_) if !self.files.contains_key(path) => Ok(OwnedWrite::Unmanaged),
            _ => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                write_atomic(path, content.as_bytes(), FILE_MODE)?;
                self.files.insert(path.to_path_buf(), hash);
                Ok(OwnedWrite::Written)
            }
        }
    }

    /// Deletes owned files that are not in `keep`, when the user has not edited them since.
    pub fn remove_stale(&mut self, keep: &HashSet<PathBuf>) -> Vec<(PathBuf, StaleRemoval)> {
        let stale: Vec<(PathBuf, String)> = self
            .files
            .iter()
            .filter(|(path, _)| !keep.contains(*path))
            .map(|(path, hash)| (path.clone(), hash.clone()))
            .collect();
        let mut removals = Vec::new();
        for (path, hash) in stale {
            let removal = match fs::read(&path) {
                Err(err) if err.kind() == io::ErrorKind::NotFound => StaleRemoval::AlreadyGone,
                Err(err) => StaleRemoval::Failed(err.to_string()),
                Ok(bytes) if content_hash(&bytes) != hash => StaleRemoval::KeptModified,
                Ok(_) => match fs::remove_file(&path) {
                    Ok(()) => StaleRemoval::Deleted,
                    Err(err) => StaleRemoval::Failed(err.to_string()),
                },
            };
            if !matches!(removal, StaleRemoval::Failed(_)) {
                self.files.remove(&path);
            }
            removals.push((path, removal));
        }
        removals
    }
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
