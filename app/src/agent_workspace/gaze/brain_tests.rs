use super::*;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

#[test]
fn create_args_include_trimmed_title() {
    assert_eq!(
        create_args(&brain("acme"), Some(" Acme Corp ")),
        vec!["brain", "create", "acme", "--title", "Acme Corp"]
    );
}

#[test]
fn create_args_skip_blank_title() {
    assert_eq!(
        create_args(&brain("acme"), Some("  ")),
        vec!["brain", "create", "acme"]
    );
}

#[test]
fn rm_args_add_force_only_when_requested() {
    assert_eq!(rm_args(&brain("acme"), false), vec!["brain", "rm", "acme"]);
    assert_eq!(
        rm_args(&brain("acme"), true),
        vec!["brain", "rm", "acme", "--force"]
    );
}

#[test]
fn rename_and_merge_args_keep_argument_order() {
    assert_eq!(
        rename_args(&brain("globex"), &brain("globex2")),
        vec!["brain", "rename", "globex", "globex2"]
    );
    assert_eq!(
        merge_args(&brain("globex"), &brain("acme")),
        vec!["brain", "merge", "globex", "acme"]
    );
}

#[test]
fn share_flag_is_added_only_when_requested() {
    assert_eq!(
        merge_args_sharing(&brain("globex"), &brain("acme"), false),
        vec!["brain", "merge", "globex", "acme"]
    );
    assert_eq!(
        merge_args_sharing(&brain("globex"), &brain("acme"), true),
        vec!["brain", "merge", "globex", "acme", "--share"]
    );
    assert_eq!(
        rename_args_sharing(&brain("globex"), &brain("acme"), false),
        vec!["brain", "rename", "globex", "acme"]
    );
    assert_eq!(
        rename_args_sharing(&brain("globex"), &brain("acme"), true),
        vec!["brain", "rename", "globex", "acme", "--share"]
    );
}

#[cfg(unix)]
#[test]
fn merge_into_shared_brain_needs_the_share_flag() {
    use std::os::unix::fs::PermissionsExt as _;

    use super::super::runner::{DEFAULT_TIMEOUT, RunRequest, run_json};

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("gaze");
    std::fs::write(
        &program,
        r#"#!/bin/sh
if [ "$4" = "acme" ] && [ "$5" != "--share" ]; then
  printf '{"schemaVersion":1,"ok":false,"command":"brain merge","error":{"code":"USAGE_ERROR","message":"acme is shared; pass --share"}}'
  exit 1
fi
printf '{"schemaVersion":1,"ok":true,"command":"brain merge","data":{"from":"%s","into":"%s","movedNotes":2,"movedRules":0,"brain":{"name":"%s"}}}' "$3" "$4" "$4"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let merge = |share: bool| -> Result<BrainMerge, GazeError> {
        warpui::r#async::block_on(run_json(RunRequest {
            program: program.clone(),
            args: merge_args_sharing(&brain("globex"), &brain("acme"), share),
            path_env: None,
            timeout: DEFAULT_TIMEOUT,
            stdin: None,
        }))
    };

    assert!(matches!(merge(false), Err(GazeError::Api { code, .. }) if code == "USAGE_ERROR"));
    assert_eq!(merge(true).unwrap().moved_notes, 2);
}

#[cfg(unix)]
#[test]
fn merges_run_in_order_and_report_partial_failure() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    use futures::FutureExt as _;

    use super::super::runner::{DEFAULT_TIMEOUT, RunRequest, run_json};

    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls");
    let program = dir.path().join("gaze");
    std::fs::write(
        &program,
        format!(
            r#"#!/bin/sh
echo "$3>$4" >> '{}'
if [ "$3" = "globex" ]; then
  printf '{{"schemaVersion":1,"ok":false,"command":"brain merge","error":{{"code":"CONFLICT","message":"globex is shared"}}}}'
  exit 1
fi
printf '{{"schemaVersion":1,"ok":true,"command":"brain merge","data":{{"from":"%s","into":"%s","movedNotes":3,"movedRules":1,"brain":{{"name":"%s"}}}}}}' "$3" "$4" "$4"
"#,
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

    let job = |from: &str, program: PathBuf| {
        (
            brain(from),
            run_json::<BrainMerge>(RunRequest {
                program,
                args: merge_args(&brain(from), &brain("acme")),
                path_env: None,
                timeout: DEFAULT_TIMEOUT,
                stdin: None,
            })
            .boxed(),
        )
    };
    let outcomes = warpui::r#async::block_on(run_merges_in_order(vec![
        job("initech", program.clone()),
        job("globex", program.clone()),
        job("contoso", program),
    ]));

    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "initech>acme\nglobex>acme\ncontoso>acme\n"
    );
    assert_eq!(outcomes[0].1.as_ref().unwrap().moved_notes, 3);
    assert_eq!(
        outcomes[1].1,
        Err(GazeError::Api {
            code: "CONFLICT".to_owned(),
            message: "globex is shared".to_owned(),
        })
    );
    assert_eq!(outcomes[2].0, brain("contoso"));
    assert!(outcomes[2].1.is_ok());
}
