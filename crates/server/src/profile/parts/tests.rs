//! Tagline, links and parts enabled, on both stores.

use disvoice_protocol::{
    AdminToken, FeatureState, LinkHandle, LinkSite, Nickname, ProfileFeatures, ProfileLink,
    ProfileLinks, PublicKey, ServerName, Tagline, Timestamp, UserId,
};

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    BootstrapStore
    + UserWriter
    + UserDirectory
    + SettingsStore
    + ProfilePartsReader
    + ProfilePartsWriter
    + ProfileFeaturesWriter
{
}

impl<S> Store for S where
    S: BootstrapStore
        + UserWriter
        + UserDirectory
        + SettingsStore
        + ProfilePartsReader
        + ProfilePartsWriter
        + ProfileFeaturesWriter
{
}

/// An initialized store with one user.
fn with_alice<S: Store>(mut store: S) -> (S, UserId) {
    let initial = InitialSettings {
        name: ServerName::new("s").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    store
        .initialize(&initial, &InitialLayout::default())
        .unwrap();
    let key = PublicKey::from_bytes([1; 32]);
    let nickname = Nickname::new("alice").unwrap();
    let alice = store.create_user(&key, &nickname, Timestamp(1)).unwrap().id;
    (store, alice)
}

fn link(site: LinkSite, handle: &str) -> ProfileLink {
    ProfileLink {
        site,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

fn links(list: &[ProfileLink]) -> ProfileLinks {
    ProfileLinks::new(list.to_vec()).unwrap()
}

fn taglines<S: Store>(store: S) {
    let (mut store, alice) = with_alice(store);
    let full = Tagline::new("x".repeat(100)).unwrap();
    let changed = change_tagline(&mut store, alice, Some(full.clone())).unwrap();
    assert_eq!(changed, Outcome::Changed);
    let same = change_tagline(&mut store, alice, Some(full.clone())).unwrap();
    assert_eq!(same, Outcome::Unchanged);
    assert_eq!(store.tagline(alice).unwrap(), Some(full));
    let removed = change_tagline(&mut store, alice, None).unwrap();
    assert_eq!(removed, Outcome::Changed);
    assert_eq!(store.tagline(alice).unwrap(), None);
    assert_eq!(
        clear_tagline(&mut store, alice).unwrap(),
        Outcome::Unchanged
    );
    let short = Tagline::new("Salut").unwrap();
    change_tagline(&mut store, alice, Some(short)).unwrap();
    assert_eq!(clear_tagline(&mut store, alice).unwrap(), Outcome::Changed);
    assert_eq!(store.tagline(alice).unwrap(), None);
    let unknown = UserId::new(99).unwrap();
    let refused = clear_tagline(&mut store, unknown).unwrap_err();
    assert!(matches!(refused, ProfileError::NotFound));
}

fn link_lists<S: Store>(store: S) {
    let (mut store, alice) = with_alice(store);
    let five = links(&[
        link(LinkSite::Twitch, "alice"),
        link(LinkSite::Github, "alice"),
        link(LinkSite::Steam, "Alice_1"),
        link(LinkSite::X, "a.b"),
        link(LinkSite::Github, "other"),
    ]);
    assert_eq!(
        change_links(&mut store, alice, &five).unwrap(),
        Outcome::Changed
    );
    assert_eq!(
        change_links(&mut store, alice, &five).unwrap(),
        Outcome::Unchanged
    );
    assert_eq!(store.links(alice).unwrap(), five);
    // Case ignored, as for duplicates; the order of the others is kept.
    remove_link(&mut store, alice, &link(LinkSite::Steam, "alice_1")).unwrap();
    let kept = links(&[
        five.as_slice()[0].clone(),
        five.as_slice()[1].clone(),
        five.as_slice()[3].clone(),
        five.as_slice()[4].clone(),
    ]);
    assert_eq!(store.links(alice).unwrap(), kept);
    let absent = remove_link(&mut store, alice, &link(LinkSite::Steam, "alice_1"));
    assert!(matches!(absent, Err(ProfileError::NotFound)));
    let other_site = remove_link(&mut store, alice, &link(LinkSite::Gitlab, "alice"));
    assert!(matches!(other_site, Err(ProfileError::NotFound)));
}

fn disabled_parts<S: Store>(store: S) {
    let (mut store, alice) = with_alice(store);
    let tagline = Tagline::new("Salut").unwrap();
    change_tagline(&mut store, alice, Some(tagline.clone())).unwrap();
    let list = links(&[link(LinkSite::Github, "alice")]);
    change_links(&mut store, alice, &list).unwrap();
    let disabled = ProfileFeatures {
        photos: FeatureState::Enabled,
        links: FeatureState::Disabled,
        taglines: FeatureState::Disabled,
    };
    store.set_profile_features(disabled).unwrap();
    let refused = change_tagline(&mut store, alice, None).unwrap_err();
    assert!(matches!(refused, ProfileError::PartDisabled(_)));
    let refused = change_links(&mut store, alice, &ProfileLinks::default()).unwrap_err();
    assert!(matches!(refused, ProfileError::PartDisabled(_)));
    // Kept while disabled, given back whole.
    let read = read_parts(&store, alice).unwrap();
    assert_eq!(read.features, disabled);
    assert_eq!(read.tagline, Some(tagline));
    assert_eq!(read.links, list);
    // An admin still removes.
    remove_link(&mut store, alice, &link(LinkSite::Github, "alice")).unwrap();
    assert_eq!(clear_tagline(&mut store, alice).unwrap(), Outcome::Changed);
    store
        .set_profile_features(ProfileFeatures::default())
        .unwrap();
    let back = read_parts(&store, alice).unwrap();
    assert_eq!(back.features, ProfileFeatures::default());
    assert_eq!((back.tagline, back.links), (None, ProfileLinks::default()));
}

#[test]
fn taglines_are_set_kept_and_cleared() {
    taglines(MemoryStore::default());
    taglines(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn links_are_replaced_whole_and_removed_one_by_one() {
    link_lists(MemoryStore::default());
    link_lists(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn disabled_parts_refuse_the_member_and_keep_the_data() {
    disabled_parts(MemoryStore::default());
    disabled_parts(SqliteStore::open_in_memory().unwrap());
}
