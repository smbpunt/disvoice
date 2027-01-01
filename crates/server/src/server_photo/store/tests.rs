//! The picture of the server on the storage (F361 to F366), each scenario on
//! both storages: memory and SQLite.

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, FileName, FileSize, Nickname, PublicKey, UploadContent, UploadSpec,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::chat::ChannelLookup;
use crate::cleanup::StorageReader;
use crate::files::{BlobIndex, Part, Signature, UploadDraft, UsageReader};
use crate::members::{Reader, TraceReader};
use crate::profile::{AvatarReader, AvatarWriter, ProfileFeaturesWriter, readable_avatar};
use crate::rights::{Company, Powers, Viewer};
use crate::roles::RolesReader;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    UploadReader
    + UploadWriter
    + SettingsStore
    + ServerPhotoReader
    + ServerPhotoWriter
    + ServerPhotoSwitch
    + AvatarReader
    + AvatarWriter
    + ProfileFeaturesWriter
    + UserWriter
    + UsageReader
    + StorageReader
    + BlobIndex
    + RolesReader
    + ChannelLookup
    + TraceReader
    + Atomic
{
}
impl<S> Store for S where
    S: UploadReader
        + UploadWriter
        + SettingsStore
        + ServerPhotoReader
        + ServerPhotoWriter
        + ServerPhotoSwitch
        + AvatarReader
        + AvatarWriter
        + ProfileFeaturesWriter
        + UserWriter
        + UsageReader
        + StorageReader
        + BlobIndex
        + RolesReader
        + ChannelLookup
        + TraceReader
        + Atomic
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

/// Picture `id`, as somebody without any right reads it (F365).
fn read<S: Store>(store: &S, id: &AvatarId) -> Option<BlobHash> {
    let reader = Reader {
        user: disvoice_protocol::UserId::new(99).unwrap(),
        viewer: Viewer::new(Powers::NONE),
        company: &Company::default(),
    };
    readable_avatar(store, reader, id).unwrap()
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
        spec: UploadSpec {
            name: FileName::new("serveur.png").unwrap(),
            size: FileSize::new(size).unwrap(),
            content: UploadContent::Avatar {
                format: AvatarFormat::Png,
                side: AvatarPixels::new(256).unwrap(),
            },
        },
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

fn refused(error: ServerPhotoError) -> ErrorCode {
    ErrorCode::from(error)
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// F361, F366: the role first, then the upload, then the state, then the
/// first bytes; a member is refused even with a good upload.
fn attach_refusals_come_in_order<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let at = |role| (root, role, Timestamp(5));
    let ready = upload(
        &mut store,
        root,
        Destination::ServerPhoto,
        Some((PNG, Signature::Png)),
    );
    let refusal = attach(&mut store, at(Powers::member()), ready).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::Forbidden);
    let avatar = upload(
        &mut store,
        root,
        Destination::Avatar,
        Some((PNG, Signature::Png)),
    );
    let refusal = attach(&mut store, at(Powers::admin()), avatar).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::UnknownUpload);
    let waiting = upload(&mut store, root, Destination::ServerPhoto, None);
    let refusal = attach(&mut store, at(Powers::admin()), waiting).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::UploadIncomplete);
    store
        .set_server_photo_state(FeatureState::Disabled)
        .unwrap();
    let refusal = attach(&mut store, at(Powers::admin()), ready).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::ServerPhotoDisabled);
    store.set_server_photo_state(FeatureState::Enabled).unwrap();
    let gif = upload(
        &mut store,
        root,
        Destination::ServerPhoto,
        Some((b"GIF89a", Signature::Gif)),
    );
    let not_an_image = attach(&mut store, at(Powers::admin()), gif).unwrap();
    assert_eq!(not_an_image, Attached::NotAnImage);
    assert!(store.upload(gif).unwrap().is_none(), "the upload is erased");
    assert_eq!(store.server_photo().unwrap(), None);
    let Attached::Set(id) = attach(&mut store, at(Powers::admin()), ready).unwrap() else {
        panic!("a new picture");
    };
    assert_eq!(shown(&store).unwrap(), Some(id));
    assert!(store.upload(ready).unwrap().is_none());
}

#[test]
fn attach_refusals_come_in_order_on_both_stores() {
    on_both(attach_refusals_come_in_order, attach_refusals_come_in_order);
}

/// F362, F365, F366: a replaced picture loses its content, a disabled one
/// is kept but neither shown nor served nor removable, the removal empties
/// it; the profile pictures disabled leave it alone.
fn replace_disable_and_remove<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let at = (root, Powers::admin(), Timestamp(5));
    let first = upload(
        &mut store,
        root,
        Destination::ServerPhoto,
        Some((PNG, Signature::Png)),
    );
    let Attached::Set(old) = attach(&mut store, at, first).unwrap() else {
        panic!("a picture");
    };
    let webp = b"RIFF\x24\0\0\0WEBPVP8 ";
    let second = upload(
        &mut store,
        root,
        Destination::ServerPhoto,
        Some((webp, Signature::Webp)),
    );
    let Attached::Set(new) = attach(&mut store, at, second).unwrap() else {
        panic!("a picture");
    };
    assert_ne!(old, new);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(PNG)]);
    assert_eq!(read(&store, &old), None);
    let photos_off = disvoice_protocol::ProfileFeatures {
        photos: FeatureState::Disabled,
        ..Default::default()
    };
    store.set_profile_features(photos_off).unwrap();
    assert_eq!(read(&store, &new), Some(hash_of(webp)));
    store
        .set_server_photo_state(FeatureState::Disabled)
        .unwrap();
    assert_eq!(shown(&store).unwrap(), None);
    assert_eq!(read(&store, &new), None);
    let refusal = remove(&mut store, Powers::admin()).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::ServerPhotoDisabled);
    assert_eq!(store.storage_usage().unwrap().server_photo_bytes, 16);
    store.set_server_photo_state(FeatureState::Enabled).unwrap();
    assert_eq!(shown(&store).unwrap(), Some(new.clone()));
    let refusal = remove(&mut store, Powers::member()).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::Forbidden);
    remove(&mut store, Powers::admin()).unwrap();
    assert_eq!(store.server_photo().unwrap(), None);
    assert_eq!(store.storage_usage().unwrap().server_photo_bytes, 0);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(webp)]);
    let refusal = remove(&mut store, Powers::admin()).unwrap_err();
    assert_eq!(refused(refusal), ErrorCode::NotFound);
}

#[test]
fn replace_disable_and_remove_on_both_stores() {
    on_both(replace_disable_and_remove, replace_disable_and_remove);
}

/// F365: the picture of the server and its upload count in no member
/// quota, the sender's included.
fn no_member_quota<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    upload(&mut store, root, Destination::ServerPhoto, None);
    assert_eq!(store.member_usage(root.user).unwrap(), 0);
    let ready = upload(
        &mut store,
        root,
        Destination::ServerPhoto,
        Some((PNG, Signature::Png)),
    );
    attach(&mut store, (root, Powers::admin(), Timestamp(5)), ready).unwrap();
    assert_eq!(store.member_usage(root.user).unwrap(), 0);
    assert_eq!(store.storage_usage().unwrap().avatars_bytes, 0);
}

#[test]
fn no_member_quota_on_both_stores() {
    on_both(no_member_quota, no_member_quota);
}
