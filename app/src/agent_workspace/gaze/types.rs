use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::GazeError;

/// The only `schemaVersion` this client understands.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// Envelope printed by every `gaze … --json` command, on success and on handled errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope<T> {
    pub ok: bool,
    #[serde(default)]
    pub command: String,
    pub schema_version: u32,
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
    #[serde(default = "Option::default")]
    pub data: Option<T>,
    #[serde(default)]
    pub error: Option<ApiError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

/// Stable error codes of the gaze contract.
pub mod error_codes {
    pub const NOT_FOUND: &str = "not_found";
    pub const ALREADY_EXISTS: &str = "already_exists";
    pub const INVALID_NAME: &str = "invalid_name";
    pub const NOT_EMPTY: &str = "not_empty";
    pub const CONFLICT: &str = "conflict";
    pub const UNSUPPORTED_AGENT: &str = "unsupported_agent";
    pub const IO: &str = "io";
    pub const INTERNAL: &str = "internal";
    pub const USAGE: &str = "usage";
    pub const USAGE_ERROR: &str = "usage_error";
}

pub fn is_error_code(code: &str, expected: &str) -> bool {
    code.eq_ignore_ascii_case(expected)
}

pub fn is_usage_error(code: &str) -> bool {
    is_error_code(code, error_codes::USAGE) || is_error_code(code, error_codes::USAGE_ERROR)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brain {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub notes: u64,
    #[serde(default)]
    pub rules: u64,
    #[serde(default)]
    pub pending: u64,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub shared: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainRename {
    pub from: String,
    pub brain: Brain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainRemoval {
    pub name: String,
    #[serde(default)]
    pub removed_notes: u64,
    #[serde(default)]
    pub removed_rules: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainMerge {
    pub from: String,
    pub into: String,
    #[serde(default)]
    pub moved_notes: u64,
    #[serde(default)]
    pub moved_rules: u64,
    pub brain: Brain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingNote {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub snippet: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub source: Option<PendingSource>,
    #[serde(default)]
    pub suggested_brains: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSource {
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAssignment {
    pub id: String,
    pub brain: String,
    pub note_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDiscard {
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupResult {
    pub agent: String,
    pub config_dir: String,
    #[serde(default)]
    pub changed: Vec<String>,
    #[serde(default)]
    pub already_configured: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListMeta {
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub offset: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotePage {
    pub notes: Vec<NoteSummary>,
    pub total: u64,
    pub offset: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub neighbors: Vec<NoteNeighbor>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteNeighbor {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub edge_kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteMove {
    pub id: String,
    pub project: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteRemoval {
    pub id: String,
    #[serde(default)]
    pub removed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleAddition {
    pub id: String,
    #[serde(default)]
    pub action: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GazeStatus {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub db_path: String,
    #[serde(default)]
    pub schema_version: Option<i64>,
    #[serde(default)]
    pub daemon: DaemonStatus,
    #[serde(default)]
    pub p2p: P2pStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub pid: Option<u64>,
    #[serde(default)]
    pub socket: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pStatus {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub peers: Vec<P2pPeer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct P2pPeer {
    pub name: String,
    #[serde(default)]
    pub last_sync: Option<String>,
    #[serde(default)]
    pub ok: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionProbe {
    schema_version: u32,
}

/// Parses one envelope from `stdout` and returns its `data`.
pub fn parse_envelope<T: DeserializeOwned>(stdout: &[u8]) -> Result<T, GazeError> {
    parse_envelope_parts(stdout).map(|(data, _)| data)
}

pub fn parse_envelope_parts<T: DeserializeOwned>(
    stdout: &[u8],
) -> Result<(T, Option<serde_json::Value>), GazeError> {
    let probe: VersionProbe =
        serde_json::from_slice(stdout).map_err(|err| GazeError::Parse(err.to_string()))?;
    if probe.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(GazeError::Incompatible(probe.schema_version));
    }
    let envelope: Envelope<T> =
        serde_json::from_slice(stdout).map_err(|err| GazeError::Parse(err.to_string()))?;
    if !envelope.ok {
        let error = envelope.error.unwrap_or(ApiError {
            code: error_codes::INTERNAL.to_owned(),
            message: "gaze reported an error without details".to_owned(),
        });
        return Err(GazeError::Api {
            code: error.code,
            message: error.message,
        });
    }
    let data = envelope
        .data
        .ok_or_else(|| GazeError::Parse("envelope has no data".to_owned()))?;
    Ok((data, envelope.meta))
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod tests;
