use std::path::PathBuf;

use uuid::Uuid;

use super::*;

#[test]
fn layout_is_relative_to_root() {
    let paths = WorkspacePaths::new("/Users/demo/.warp-oss");
    let acme = AccountName::new("acme").unwrap();
    let session = SessionId(Uuid::from_u128(0x3f0c1e2a_5b6d_4e7f_8a9b_0c1d2e3f4a5b));

    assert_eq!(
        paths.account_dir(&acme),
        PathBuf::from("/Users/demo/.warp-oss/accounts/acme")
    );
    assert_eq!(
        paths.accounts_trash_dir(),
        PathBuf::from("/Users/demo/.warp-oss/accounts/.trash")
    );
    assert_eq!(
        paths.rules_source(),
        PathBuf::from("/Users/demo/.warp-oss/rules/RULES.md")
    );
    assert_eq!(
        paths.subagents_source_dir(),
        PathBuf::from("/Users/demo/.warp-oss/agents")
    );
    assert_eq!(
        paths.brain_session_file(session),
        PathBuf::from(
            "/Users/demo/.warp-oss/brain_sessions/3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b.json"
        )
    );
    assert_eq!(
        paths.sync_state_dir(),
        PathBuf::from("/Users/demo/.warp-oss/state/agent_workspace")
    );
    assert_eq!(
        paths.antigravity_plugin_dir(),
        PathBuf::from("/Users/demo/.warp-oss/build/antigravity-plugin")
    );
}
