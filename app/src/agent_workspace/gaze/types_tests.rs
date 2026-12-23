use super::*;

const BRAIN_LS: &str = r#"{"ok":true,"command":"brain ls","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z",
 "meta":{"count":2},
 "data":[
  {"name":"acme","title":"Acme","notes":128,"rules":6,"pending":0,"createdAt":"2026-01-10T09:00:00Z","updatedAt":"2026-12-20T18:30:00Z"},
  {"name":"globex","title":"Globex","notes":12,"rules":0,"pending":0,"createdAt":"2026-11-02T12:00:00Z","updatedAt":"2026-11-02T12:00:00Z"}]}"#;

const BRAIN: &str = r#"{"name":"acme","title":"Acme","notes":128,"rules":6,"pending":0,"createdAt":"2026-01-10T09:00:00Z","updatedAt":"2026-12-20T18:30:00Z"}"#;

fn ok_envelope(command: &str, data: &str) -> String {
    format!(
        r#"{{"ok":true,"command":"{command}","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z","meta":{{}},"data":{data}}}"#
    )
}

#[test]
fn brain_ls_fixture_parses() {
    let brains: Vec<Brain> = parse_envelope(BRAIN_LS.as_bytes()).unwrap();
    assert_eq!(brains.len(), 2);
    assert_eq!(brains[0].name, "acme");
    assert_eq!(brains[0].title.as_deref(), Some("Acme"));
    assert_eq!(brains[0].notes, 128);
    assert_eq!(brains[0].rules, 6);
    assert_eq!(brains[1].name, "globex");
}

#[test]
fn brain_mutation_fixtures_parse() {
    let created: Brain = parse_envelope(ok_envelope("brain create", BRAIN).as_bytes()).unwrap();
    assert_eq!(created.name, "acme");

    let renamed: BrainRename = parse_envelope(
        ok_envelope(
            "brain rename",
            &format!(r#"{{"from":"globex","brain":{BRAIN}}}"#),
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(renamed.from, "globex");
    assert_eq!(renamed.brain.name, "acme");

    let removed: BrainRemoval = parse_envelope(
        ok_envelope(
            "brain rm",
            r#"{"name":"acme","removedNotes":0,"removedRules":0}"#,
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(removed.name, "acme");

    let merged: BrainMerge = parse_envelope(
        ok_envelope(
            "brain merge",
            &format!(
                r#"{{"from":"globex","into":"acme","movedNotes":12,"movedRules":0,"brain":{BRAIN}}}"#
            ),
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(merged.moved_notes, 12);
    assert_eq!(merged.into, "acme");
}

#[test]
fn pending_fixtures_parse() {
    let pending: Vec<PendingNote> = parse_envelope(
        br#"{"ok":true,"command":"pending ls","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z","meta":{"count":2,"total":2},
 "data":[
  {"id":"p_7k2m9x","kind":"decision","title":"Use tmp+rename for session files",
   "snippet":"Warp writes the brains file atomically","createdAt":"2026-12-22T19:55:00Z",
   "source":{"agent":"claude","sessionId":"3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b","cwd":"/Users/demo/dev/acme"},
   "suggestedBrains":["acme","globex"]},
  {"id":"p_demo0002","kind":"unknown_kind","source":{"agent":null,"sessionId":null,"cwd":null}}]}"#,
    )
    .unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].suggested_brains, vec!["acme", "globex"]);
    assert_eq!(
        pending[0].source.as_ref().unwrap().session_id.as_deref(),
        Some("3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b")
    );
    assert_eq!(pending[1].kind, "unknown_kind");
    assert!(pending[1].suggested_brains.is_empty());
    assert_eq!(pending[1].source, Some(PendingSource::default()));

    let assigned: PendingAssignment = parse_envelope(
        ok_envelope(
            "pending assign",
            r#"{"id":"p_7k2m9x","brain":"acme","noteId":"n_demo0001"}"#,
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(assigned.note_id, "n_demo0001");

    let discarded: PendingDiscard =
        parse_envelope(ok_envelope("pending discard", r#"{"id":"p_7k2m9x"}"#).as_bytes()).unwrap();
    assert_eq!(discarded.id, "p_7k2m9x");
}

#[test]
fn setup_fixture_parses() {
    let setup: SetupResult = parse_envelope(
        ok_envelope(
            "setup",
            r#"{"agent":"claude","configDir":"/Users/demo/.warp-oss/accounts/acme/claude","changed":["settings.json"],"alreadyConfigured":false}"#,
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(setup.agent, "claude");
    assert_eq!(setup.changed, vec!["settings.json"]);
    assert!(!setup.already_configured);
}

#[test]
fn error_envelope_maps_to_api_error() {
    let result: Result<BrainRemoval, _> = parse_envelope(
        br#"{"ok":false,"command":"brain rm","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z",
 "error":{"code":"not_empty","message":"brain 'acme' has 128 notes; use --force"}}"#,
    );
    assert_eq!(
        result,
        Err(GazeError::Api {
            code: error_codes::NOT_EMPTY.to_owned(),
            message: "brain 'acme' has 128 notes; use --force".to_owned(),
        })
    );
}

#[test]
fn schema_version_2_is_incompatible() {
    let result: Result<Vec<Brain>, _> =
        parse_envelope(br#"{"ok":true,"command":"brain ls","schemaVersion":2,"data":[]}"#);
    assert_eq!(result, Err(GazeError::Incompatible(2)));
}

#[test]
fn garbage_is_a_parse_error() {
    let result: Result<Vec<Brain>, _> = parse_envelope(b"not json");
    assert!(matches!(result, Err(GazeError::Parse(_))));
    let missing_data: Result<Vec<Brain>, _> =
        parse_envelope(br#"{"ok":true,"command":"brain ls","schemaVersion":1}"#);
    assert!(matches!(missing_data, Err(GazeError::Parse(_))));
}

#[test]
fn ls_fixture_returns_rows_and_meta() {
    let stdout = r#"{"ok":true,"command":"ls","schemaVersion":1,"meta":{"count":1,"total":120,"offset":50},
 "data":[{"id":"n_1","title":"Use tmp and rename","kind":"decision","pinned":true,"until":null,"createdAt":"2026-12-01T10:00:00Z","updatedAt":"2026-12-02T10:00:00Z"}]}"#;
    let (notes, meta): (Vec<NoteSummary>, _) = parse_envelope_parts(stdout.as_bytes()).unwrap();
    assert_eq!(notes[0].title, "Use tmp and rename");
    assert!(notes[0].pinned);
    let meta: ListMeta = serde_json::from_value(meta.unwrap()).unwrap();
    assert_eq!(
        meta,
        ListMeta {
            count: 1,
            total: 120,
            offset: 50
        }
    );
}

#[test]
fn show_fixture_parses_neighbors() {
    let data = r#"{"id":"n_1","project":"acme","kind":"fact","title":"Deploy window","body":"Fridays are frozen","source":"user","sourceRef":null,"pinned":false,"until":null,"createdAt":"2026-12-01T10:00:00Z","updatedAt":"2026-12-01T10:00:00Z","hits":3,
 "neighbors":[{"id":"n_2","title":"Release train","kind":"decision","edgeKind":"similar"}]}"#;
    let note: Note = parse_envelope(ok_envelope("show", data).as_bytes()).unwrap();
    assert_eq!(note.project, "acme");
    assert_eq!(note.body, "Fridays are frozen");
    assert_eq!(note.neighbors[0].edge_kind, "similar");
}

#[test]
fn status_fixture_parses_daemon_and_peers() {
    let data = r#"{"version":"0.10.0","dbPath":"/Users/demo/.gaze/gaze.db","schemaVersion":7,
 "daemon":{"running":true,"pid":4242,"socket":"/Users/demo/.gaze/gaze.sock"},
 "p2p":{"enabled":true,"port":7420,"projects":["acme"],"peers":[{"name":"globex-laptop","lastSync":"2026-12-22T10:00:00Z","ok":true}]}}"#;
    let status: GazeStatus = parse_envelope(ok_envelope("status", data).as_bytes()).unwrap();
    assert_eq!(status.schema_version, Some(7));
    assert_eq!(status.daemon.pid, Some(4242));
    assert_eq!(status.p2p.peers[0].name, "globex-laptop");

    let empty = r#"{"version":"0.10.0","dbPath":"/tmp/x.db","schemaVersion":null,"daemon":{"running":false,"pid":null,"socket":"/tmp/x.sock"},"p2p":{"enabled":false,"port":7420,"projects":[],"peers":[]}}"#;
    let status: GazeStatus = parse_envelope(ok_envelope("status", empty).as_bytes()).unwrap();
    assert_eq!(status.schema_version, None);
    assert!(!status.daemon.running);
}

#[test]
fn error_codes_compare_without_case() {
    assert!(is_error_code("NOT_FOUND", error_codes::NOT_FOUND));
    assert!(is_usage_error("USAGE_ERROR"));
    assert!(is_usage_error("usage"));
    assert!(!is_usage_error("not_found"));
}

#[test]
fn brain_shared_flag_defaults_to_false_and_parses_when_present() {
    let legacy: Brain = serde_json::from_str(BRAIN).unwrap();
    assert!(!legacy.shared);

    let shared: Brain =
        serde_json::from_str(r#"{"name":"initech","notes":3,"rules":1,"shared":true}"#).unwrap();
    assert!(shared.shared);
}
