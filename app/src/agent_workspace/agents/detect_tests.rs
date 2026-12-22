use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::*;

fn install(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn custom(id: &str, command: &str, detect: Option<&str>) -> CustomAgent {
    CustomAgent {
        id: id.to_owned(),
        name: id.to_owned(),
        command: command.to_owned(),
        detect: detect.map(str::to_owned),
        env: BTreeMap::new(),
        account_env: BTreeMap::new(),
    }
}

#[test]
fn detects_builtins_in_given_path() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let claude = install(first.path(), "claude");
    let cursor = install(second.path(), "agent");
    let path_env = std::env::join_paths([first.path(), second.path()]).unwrap();

    let result = detect_all(&[], path_env.to_str());

    assert_eq!(
        result.builtins.get(&BuiltinAgent::Claude),
        Some(&DetectionState::Found(claude))
    );
    assert_eq!(
        result.builtins.get(&BuiltinAgent::Cursor),
        Some(&DetectionState::Found(cursor))
    );
    for agent in [
        BuiltinAgent::Codex,
        BuiltinAgent::OpenCode,
        BuiltinAgent::Antigravity,
        BuiltinAgent::Gemini,
    ] {
        assert_eq!(
            result.builtins.get(&agent),
            Some(&DetectionState::NotFound),
            "{agent:?}"
        );
    }
}

#[test]
fn custom_detect_defaults_to_first_word() {
    let dir = tempfile::tempdir().unwrap();
    let globex = install(dir.path(), "globex-bot");
    let path_env = dir.path().to_str().unwrap().to_owned();
    let agents = [
        custom("globex", "globex-bot --tui", None),
        custom("wrapped", "env FOO=1 globex-bot", Some("globex-bot")),
        custom("missing", "acme-agent", None),
    ];

    let result = detect_all(&agents, Some(&path_env));

    assert_eq!(result.custom.get("globex"), Some(&Some(globex.clone())));
    assert_eq!(result.custom.get("wrapped"), Some(&Some(globex)));
    assert_eq!(result.custom.get("missing"), Some(&None));
}

#[test]
fn absolute_detect_path_is_checked_directly() {
    let dir = tempfile::tempdir().unwrap();
    let tool = install(dir.path(), "acme-agent");
    let agents = [custom(
        "acme",
        "acme-agent",
        Some(tool.to_str().unwrap()),
    )];

    let result = detect_all(&agents, Some(""));

    assert_eq!(result.custom.get("acme"), Some(&Some(tool)));
}

#[test]
fn blank_executable_is_never_found() {
    assert_eq!(resolve("  ", Some("/usr/bin")), None);
}
