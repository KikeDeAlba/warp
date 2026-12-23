use super::*;
use crate::agent_workspace::gaze::types::P2pStatus;

fn brain(name: &str, shared: bool) -> Brain {
    Brain {
        name: name.to_owned(),
        title: None,
        notes: 0,
        rules: 0,
        pending: 0,
        created_at: None,
        updated_at: None,
        shared,
    }
}

#[test]
fn listed_shared_brain_is_shared_even_without_status() {
    let snapshot = SharingSnapshot::new(&[brain("acme", true)], None);
    assert_eq!(snapshot.sharing("acme"), Sharing::Shared);
}

#[test]
fn status_projects_back_up_the_brain_flag() {
    let snapshot = SharingSnapshot::new(
        &[brain("acme", false), brain("globex", false)],
        Some(vec!["globex".to_owned()]),
    );
    assert_eq!(snapshot.sharing("globex"), Sharing::Shared);
    assert_eq!(snapshot.sharing("acme"), Sharing::Private);
    assert_eq!(snapshot.sharing("initech"), Sharing::Private);
}

#[test]
fn unknown_status_is_treated_as_shared() {
    let snapshot = SharingSnapshot::new(&[brain("acme", false)], None);
    let sharing = snapshot.sharing("acme");
    assert_eq!(sharing, Sharing::Unknown);
    assert!(sharing.needs_consent());
    assert!(!sharing.allows(false));
    assert!(sharing.allows(true));
    assert!(sharing.share_flag(true));
    let message = sharing.consent_message("acme").unwrap();
    assert!(message.contains("Could not confirm"));
    assert!(message.contains(SHARED_CONSENT));
}

#[test]
fn private_destination_needs_no_consent_and_no_share_flag() {
    let sharing = Sharing::Private;
    assert!(!sharing.needs_consent());
    assert!(sharing.allows(false));
    assert!(!sharing.share_flag(true));
    assert_eq!(sharing.consent_message("acme"), None);
    assert_eq!(sharing.destination_label("acme"), "acme");
}

#[test]
fn shared_destination_is_marked_and_explains_the_sync() {
    let sharing = Sharing::Shared;
    assert_eq!(sharing.destination_label("acme"), "acme (shared)");
    assert_eq!(
        sharing.consent_message("acme").as_deref(),
        Some("acme is shared with peers; will sync to them.")
    );
    assert!(sharing.consent_checkbox_label().contains(SHARED_CONSENT));
}

#[test]
fn configured_projects_count_as_shared_even_while_p2p_is_off() {
    let status = GazeStatus {
        p2p: P2pStatus {
            enabled: false,
            projects: vec!["acme".to_owned()],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(shared_projects(&status), vec!["acme".to_owned()]);
}
