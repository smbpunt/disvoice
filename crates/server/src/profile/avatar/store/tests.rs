//! Pictures on the storage (F298 to F303), each scenario on both storages:
//! memory and SQLite.

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, FeatureState, FileName, FileSize, Nickname, ProfileFeatures,
    PublicKey, UploadContent, UploadSpec,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::full_draft;
use crate::chat::{MessageDraft, MessageReader, MessageWriter};
use crate::files::{BlobIndex, Part, Signature, UploadDraft, UsageReader};
use crate::layout::ChannelWriter;
use crate::moderation::AdminKeys;
use crate::profile::ProfileFeaturesWriter;
use crate::rights::{Company, Viewer};
use crate::roles::RolesReader;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    UploadReader
    + UploadWriter
    + SettingsStore
    + AvatarReader
    + AvatarWriter
    + crate::server_photo::ServerPhotoReader
    + UserDirectory
    + UserWriter
    + UsageReader
    + BlobIndex
    + ProfileFeaturesWriter
    + Atomic
    + MessageReader
    + MessageWriter
    + ChannelWriter
    + RolesReader
    + AdminKeys
    + ChannelLookup
    + TraceReader
{
}
impl<S> Store for S where
    S: UploadReader
        + UploadWriter
        + SettingsStore
        + AvatarReader
        + AvatarWriter
        + crate::server_photo::ServerPhotoReader
        + UserDirectory
        + UserWriter
        + UsageReader
        + BlobIndex
        + ProfileFeaturesWriter
        + Atomic
        + MessageReader
        + MessageWriter
        + ChannelWriter
        + RolesReader
        + AdminKeys
        + ChannelLookup
        + TraceReader
{
}

fn initialized<S: BootstrapStore>(mut store: S) -> S {
    let settings = InitialSettings {
        name: disvoice_protocol::ServerName::new("Serveur").unwrap(),
        password: None,
        admin_token: disvoice_protocol::AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    store
        .initialize(&settings, &InitialLayout::default())
        .unwrap();
    store
}

fn on_both(scenario_memory: fn(MemoryStore), scenario_sqlite: fn(SqliteStore)) {
    scenario_memory(initialized(MemoryStore::default()));
    scenario_sqlite(initialized(SqliteStore::open_in_memory().unwrap()));
}

fn hash_of(bytes: &[u8]) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    BlobHash::finish(hasher)
}

/// A user and their session number 1.
fn session<S: Store>(store: &mut S, key: u8) -> SessionKey {
    let nickname = Nickname::new(format!("user{key}")).unwrap();
    let user = store
        .create_user(&PublicKey::from_bytes([key; 32]), &nickname, Timestamp(0))
        .unwrap();
    SessionKey {
        user: user.id,
        serial: 1,
    }
}

/// Picture `id`, as `user` may read it with what their roles give them.
fn seen_by<S: Store>(store: &S, user: UserId, id: &AvatarId) -> Option<BlobHash> {
    let reader = Reader {
        user,
        viewer: Viewer::new(store.roles_now().unwrap().powers_of(user).unwrap()),
        company: &Company::default(),
    };
    readable_avatar(store, reader, id).unwrap()
}

fn picture(size: u64) -> UploadSpec {
    UploadSpec {
        name: FileName::new("moi.png").unwrap(),
        size: FileSize::new(size).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).unwrap(),
        },
    }
}

/// A pending upload of `owner` for `destination`, received with `bytes`
/// and `signature` if given.
fn upload<S: Store>(
    store: &mut S,
    owner: SessionKey,
    destination: Destination,
    received: Option<(&[u8], Signature)>,
) -> UploadId {
    let size = received.map_or(3, |(bytes, _)| bytes.len() as u64);
    let draft = UploadDraft {
        owner,
        destination,
        spec: picture(size),
        expires_at: Timestamp(1_000),
    };
    let id = store.insert_upload(&draft).unwrap();
    if let Some((bytes, signature)) = received {
        let content = (&hash_of(bytes), bytes.len() as u64);
        store
            .record_part(id, Part::File, content, signature)
            .unwrap();
    }
    id
}

fn photos<S: Store>(store: &mut S, state: FeatureState) {
    let features = ProfileFeatures {
        photos: state,
        ..ProfileFeatures::default()
    };
    store.set_profile_features(features).unwrap();
}

fn refused(error: AvatarError) -> ErrorCode {
    ErrorCode::from(error)
}

fn attach_refusals_come_in_order<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let other_session = SessionKey { serial: 2, ..alice };
    let now = (alice, Timestamp(0));
    let theirs = upload(
        &mut store,
        other_session,
        Destination::Avatar,
        Some((b"\x89PNG\r\n\x1a\n", Signature::Png)),
    );
    let refusal = attach(&mut store, now, theirs).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::UnknownUpload);
    let waiting = upload(&mut store, alice, Destination::Avatar, None);
    photos(&mut store, FeatureState::Disabled);
    let refusal = attach(&mut store, now, waiting).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::UploadIncomplete);
    let png = upload(
        &mut store,
        alice,
        Destination::Avatar,
        Some((b"\x89PNG\r\n\x1a\n", Signature::Png)),
    );
    let refusal = attach(&mut store, now, png).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::ProfilePartDisabled);
    assert!(
        store.upload(png).unwrap().is_some(),
        "a refused upload stays"
    );
    let late = (alice, Timestamp(1_000));
    photos(&mut store, FeatureState::Enabled);
    let refusal = attach(&mut store, late, png).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::UnknownUpload, "expired");
}

#[test]
fn attach_refusals_come_in_order_on_both_stores() {
    on_both(attach_refusals_come_in_order, attach_refusals_come_in_order);
}

fn a_file_that_is_no_picture_is_dropped<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let gif = upload(
        &mut store,
        alice,
        Destination::Avatar,
        Some((b"GIF89a", Signature::Gif)),
    );
    let attached = attach(&mut store, (alice, Timestamp(0)), gif).unwrap();
    assert_eq!(attached, Attached::NotAnImage);
    assert!(store.upload(gif).unwrap().is_none());
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"GIF89a")]);
    assert_eq!(store.avatar_of(alice.user).unwrap(), None);
}

#[test]
fn a_file_that_is_no_picture_is_dropped_on_both_stores() {
    on_both(
        a_file_that_is_no_picture_is_dropped,
        a_file_that_is_no_picture_is_dropped,
    );
}

fn a_new_picture_replaces_the_old_one<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let now = (alice, Timestamp(0));
    let first = upload(
        &mut store,
        alice,
        Destination::Avatar,
        Some((b"\xff\xd8\xffun", Signature::Jpeg)),
    );
    let Attached::Set(old) = attach(&mut store, now, first).unwrap() else {
        panic!("picture expected");
    };
    assert_eq!(store.avatar_of(alice.user).unwrap(), Some(old.clone()));
    assert_eq!(store.avatar_bytes(alice.user).unwrap(), 5);
    assert_eq!(store.member_usage(alice.user).unwrap(), 5);
    assert!(store.take_unreferenced().unwrap().is_empty());
    let second = upload(
        &mut store,
        alice,
        Destination::Avatar,
        Some((b"\xff\xd8\xffdeux", Signature::Jpeg)),
    );
    let Attached::Set(new) = attach(&mut store, now, second).unwrap() else {
        panic!("picture expected");
    };
    assert_ne!(new, old, "a new picture, a new identifier");
    assert_eq!(store.avatar_content(&old).unwrap(), None);
    assert_eq!(
        store.avatar_content(&new).unwrap(),
        Some((alice.user, hash_of(b"\xff\xd8\xffdeux")))
    );
    assert_eq!(
        store.take_unreferenced().unwrap(),
        [hash_of(b"\xff\xd8\xffun")]
    );
    assert_eq!(store.member_usage(alice.user).unwrap(), 7);
}

#[test]
fn a_new_picture_replaces_the_old_one_on_both_stores() {
    on_both(
        a_new_picture_replaces_the_old_one,
        a_new_picture_replaces_the_old_one,
    );
}

fn removal_checks_the_right_then_the_picture<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let bob = session(&mut store, 2);
    let png = upload(
        &mut store,
        bob,
        Destination::Avatar,
        Some((b"\x89PNG\r\n\x1a\n", Signature::Png)),
    );
    attach(&mut store, (bob, Timestamp(0)), png).unwrap();
    let admin = session(&mut store, 3).user;
    let key = store.user_by_id(admin).unwrap().unwrap().public_key;
    store.add_admin_key(&key, Timestamp(0)).unwrap();
    let member = alice.user;
    let unknown = disvoice_protocol::UserId::new(99).unwrap();
    assert_eq!(
        refused(remove(&mut store, member, (bob.user, Met::NOWHERE)).unwrap_err()),
        ErrorCode::Forbidden
    );
    assert_eq!(
        refused(remove(&mut store, member, (unknown, Met::NOWHERE)).unwrap_err()),
        ErrorCode::Forbidden
    );
    assert_eq!(
        refused(remove(&mut store, admin, (unknown, Met::NOWHERE)).unwrap_err()),
        ErrorCode::NotFound
    );
    assert_eq!(
        refused(remove(&mut store, member, (alice.user, Met::NOWHERE)).unwrap_err()),
        ErrorCode::NotFound
    );
    photos(&mut store, FeatureState::Disabled);
    let own = bob.user;
    assert_eq!(
        refused(remove(&mut store, own, (bob.user, Met::NOWHERE)).unwrap_err()),
        ErrorCode::ProfilePartDisabled
    );
    // Disabled pictures are not served, but still counted.
    let id = store.avatar_of(bob.user).unwrap().unwrap();
    assert_eq!(seen_by(&store, admin, &id), None);
    assert_eq!(store.member_usage(bob.user).unwrap(), 8);
    assert!(remove(&mut store, admin, (bob.user, Met::NOWHERE)).is_ok());
    assert_eq!(store.avatar_of(bob.user).unwrap(), None);
    assert_eq!(
        refused(remove(&mut store, admin, (bob.user, Met::NOWHERE)).unwrap_err()),
        ErrorCode::NotFound
    );
    assert_eq!(
        store.take_unreferenced().unwrap(),
        [hash_of(b"\x89PNG\r\n\x1a\n")]
    );
}

#[test]
fn removal_checks_the_right_then_the_picture_on_both_stores() {
    on_both(
        removal_checks_the_right_then_the_picture,
        removal_checks_the_right_then_the_picture,
    );
}

fn messages_carry_the_picture_of_their_author<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let draft = full_draft("salon", OwnSettings::default());
    let channel_id = store.insert_channel(&draft).unwrap();
    let message = MessageDraft {
        channel_id,
        author_id: alice.user,
        body: Some(disvoice_protocol::MessageBody::new("salut").unwrap()),
        created_at: Timestamp(0),
        reply_to: None,
    };
    let id = store.insert_message(&message).unwrap();
    let read = |store: &S| store.message(id).unwrap().unwrap().author_avatar;
    assert_eq!(read(&store), None);
    let png = upload(
        &mut store,
        alice,
        Destination::Avatar,
        Some((b"\x89PNG\r\n\x1a\n", Signature::Png)),
    );
    let Attached::Set(avatar) = attach(&mut store, (alice, Timestamp(0)), png).unwrap() else {
        panic!("picture expected");
    };
    assert_eq!(read(&store), Some(avatar));
    remove(&mut store, alice.user, (alice.user, Met::NOWHERE)).unwrap();
    assert_eq!(read(&store), None);
}

#[test]
fn messages_carry_the_picture_of_their_author_on_both_stores() {
    on_both(
        messages_carry_the_picture_of_their_author,
        messages_carry_the_picture_of_their_author,
    );
}
