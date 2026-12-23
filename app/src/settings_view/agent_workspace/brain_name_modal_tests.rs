use super::*;

fn name(value: &str) -> BrainName {
    BrainName::new(value).unwrap()
}

#[test]
fn rename_into_a_shared_name_needs_consent() {
    let snapshot = SharingSnapshot::new(&[], Some(vec!["globex".to_owned()]));
    let rename = BrainNameMode::Rename { from: name("acme") };
    assert_eq!(
        rename_sharing(&rename, &snapshot, "globex"),
        Sharing::Shared
    );
    assert_eq!(
        rename_sharing(&rename, &snapshot, "initech"),
        Sharing::Private
    );
    assert_eq!(rename_sharing(&rename, &snapshot, "acme"), Sharing::Private);
}

#[test]
fn rename_with_unknown_status_is_treated_as_shared_and_create_never_is() {
    let snapshot = SharingSnapshot::new(&[], None);
    let rename = BrainNameMode::Rename { from: name("acme") };
    assert_eq!(
        rename_sharing(&rename, &snapshot, "globex"),
        Sharing::Unknown
    );
    assert_eq!(
        rename_sharing(&BrainNameMode::Create, &snapshot, "globex"),
        Sharing::Private
    );
}
