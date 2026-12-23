use std::collections::HashSet;

use super::*;

#[test]
fn absent_file_is_written_and_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agents").join("reviewer.md");
    let mut manifest = Manifest::empty();

    assert_eq!(
        manifest.write_owned(&path, "v1").unwrap(),
        OwnedWrite::Written
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "v1");
    assert_eq!(manifest.files.get(&path), Some(&content_hash(b"v1")));

    assert_eq!(
        manifest.write_owned(&path, "v1").unwrap(),
        OwnedWrite::Unchanged
    );
    assert_eq!(
        manifest.write_owned(&path, "v2").unwrap(),
        OwnedWrite::Written
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "v2");
}

#[test]
fn unmanaged_file_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reviewer.md");
    fs::write(&path, "the user's own agent").unwrap();
    let mut manifest = Manifest::empty();

    assert_eq!(
        manifest.write_owned(&path, "warp").unwrap(),
        OwnedWrite::Unmanaged
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "the user's own agent");
    assert!(manifest.files.is_empty());
}

#[test]
fn identical_unmanaged_file_is_adopted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reviewer.md");
    fs::write(&path, "same").unwrap();
    let mut manifest = Manifest::empty();
    assert_eq!(
        manifest.write_owned(&path, "same").unwrap(),
        OwnedWrite::Unchanged
    );
    assert!(manifest.files.contains_key(&path));
}

#[test]
fn removed_subagent_file_is_deleted_if_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("kept.md");
    let stale = dir.path().join("stale.md");
    let edited = dir.path().join("edited.md");
    let gone = dir.path().join("gone.md");
    let mut manifest = Manifest::empty();
    for path in [&kept, &stale, &edited, &gone] {
        manifest.write_owned(path, "warp").unwrap();
    }
    fs::write(&edited, "edited by the user").unwrap();
    fs::remove_file(&gone).unwrap();

    let keep: HashSet<PathBuf> = [kept.clone()].into_iter().collect();
    let mut removals = manifest.remove_stale(&keep, &[dir.path().to_path_buf()]);
    removals.sort_by(|a, b| a.0.cmp(&b.0));

    assert_eq!(
        removals,
        vec![
            (edited.clone(), StaleRemoval::KeptModified),
            (gone.clone(), StaleRemoval::AlreadyGone),
            (stale.clone(), StaleRemoval::Deleted),
        ]
    );
    assert!(kept.exists());
    assert!(!stale.exists());
    assert!(edited.exists());
    assert_eq!(manifest.files.keys().collect::<Vec<_>>(), vec![&kept]);
}

#[test]
fn manifest_round_trips_and_tolerates_garbage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state").join(MANIFEST_FILE);
    assert_eq!(Manifest::load(&path), Manifest::empty());

    let mut manifest = Manifest::empty();
    manifest.files.insert(
        PathBuf::from("/Users/demo/.claude/agents/reviewer.md"),
        "abc".to_owned(),
    );
    manifest.antigravity_hash = Some("def".to_owned());
    manifest.save(&path).unwrap();
    assert_eq!(Manifest::load(&path), manifest);

    fs::write(&path, "not json").unwrap();
    assert_eq!(Manifest::load(&path), Manifest::empty());
}

#[test]
fn file_edited_after_warp_wrote_it_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reviewer.md");
    let mut manifest = Manifest::empty();
    manifest.write_owned(&path, "v1").unwrap();
    fs::write(&path, "edited by the user").unwrap();

    assert_eq!(
        manifest.write_owned(&path, "v2").unwrap(),
        OwnedWrite::Unmanaged
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "edited by the user");
}

#[test]
fn stale_entries_outside_known_dirs_are_forgotten_not_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join("agents");
    fs::create_dir_all(&agents).unwrap();
    let elsewhere = dir.path().join("important.txt");
    let nested = agents.join("deep").join("x.md");
    let traversal = agents.join("..").join("important.txt");
    fs::write(&elsewhere, "keep me").unwrap();
    let mut manifest = Manifest::empty();
    for path in [&elsewhere, &nested, &traversal] {
        manifest
            .files
            .insert(path.clone(), content_hash(b"keep me"));
    }
    manifest
        .files
        .insert(PathBuf::from("relative.md"), content_hash(b"keep me"));

    let removals = manifest.remove_stale(&HashSet::new(), std::slice::from_ref(&agents));

    assert_eq!(removals.len(), 4);
    assert!(
        removals
            .iter()
            .all(|(_, removal)| *removal == StaleRemoval::OutsideDestinations)
    );
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep me");
    assert!(manifest.files.is_empty());
}

#[cfg(unix)]
#[test]
fn manifest_is_private() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(MANIFEST_FILE);
    Manifest::empty().save(&path).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
