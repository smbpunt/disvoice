//! The theme of the server on the storage, each scenario on both storages:
//! memory and SQLite.

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, FileName, FileSize, Nickname, PublicKey, QuotaBytes,
    StorageLimits, UploadSpec,
};
use disvoice_theme::BuiltIn;
use sha2::{Digest, Sha256};

use super::super::check::{Image, check_values};
use super::*;
use crate::administration::LimitsWriter;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::cleanup::StorageReader;
use crate::files::{BlobIndex, Part, Signature, UploadDraft};
use crate::rights::Powers;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    UploadReader
    + UploadWriter
    + UsageReader
    + SettingsStore
    + LimitsWriter
    + ServerThemeReader
    + ServerThemeWriter
    + UserWriter
    + StorageReader
    + BlobIndex
    + Atomic
{
}
impl<S> Store for S where
    S: UploadReader
        + UploadWriter
        + UsageReader
        + SettingsStore
        + LimitsWriter
        + ServerThemeReader
        + ServerThemeWriter
        + UserWriter
        + StorageReader
        + BlobIndex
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
    let layout = InitialLayout::default();
    store.initialize(&settings, &layout).unwrap();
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
    let key = PublicKey::from_bytes([key; 32]);
    let user = store.create_user(&key, &nickname, Timestamp(0)).unwrap();
    SessionKey {
        user: user.id,
        serial: 1,
    }
}

/// A pending background image of `owner`, received with `bytes` if given.
fn upload<S: Store>(store: &mut S, owner: SessionKey, received: Option<&[u8]>) -> UploadId {
    let size = received.map_or(3, |bytes| bytes.len() as u64);
    let draft = UploadDraft {
        owner,
        destination: Destination::ThemeBackground,
        spec: UploadSpec {
            name: FileName::new("fond.png").unwrap(),
            size: FileSize::new(size).unwrap(),
            content: UploadContent::Background {
                format: BackgroundFormat::Png,
                dimensions: BackgroundDimensions::new(2_560, 1_440).unwrap(),
            },
        },
        expires_at: Timestamp(1_000),
    };
    let id = store.insert_upload(&draft).unwrap();
    if let Some(bytes) = received {
        let content = (&hash_of(bytes), size);
        store
            .record_part(id, Part::File, content, Signature::Png)
            .unwrap();
    }
    id
}

/// Values of a theme named `name`, without image: whether they go with one
/// was checked before.
fn values(name: &str) -> CheckedValues {
    let name = format!("\"{name}\"");
    let text = BuiltIn::Neon.source().replacen("\"Neon\"", &name, 1);
    check_values(ThemeValues::new(text).unwrap(), Image::Absent).unwrap()
}

/// The image of `upload`, as if its header had been read.
fn checked(upload: UploadId, bytes: &[u8]) -> CheckedImage {
    CheckedImage {
        upload,
        content: hash_of(bytes),
    }
}

fn code(error: ServerThemeError) -> ErrorCode {
    ErrorCode::from(error)
}

/// F507, F512: a theme is replaced whole, under a new identifier, and only
/// its image is read under it; the content of the previous image has no
/// reference left, then neither has the last one.
fn a_theme_is_replaced_then_removed<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let at = (root, Powers::admin(), Timestamp(5));
    assert_eq!(store.server_theme_id().unwrap(), None);
    let first = upload(&mut store, root, Some(b"braise"));
    let old = put(
        &mut store,
        at,
        &values("Braise"),
        Some(&checked(first, b"braise")),
    )
    .unwrap();
    assert!(store.upload(first).unwrap().is_none(), "no longer pending");
    let stored = store.server_theme().unwrap().unwrap();
    assert_eq!((stored.id, &stored.values), (old, values("Braise").text()));
    let public = stored.into_public().background.unwrap();
    assert_eq!(public.size.get(), 6);
    assert_eq!(public.dimensions.width().get(), 2_560);
    let content = readable_background(&store, old).unwrap();
    assert_eq!(content, Some(hash_of(b"braise")));
    assert_eq!(store.storage_usage().unwrap().server_theme_bytes, 6);
    assert!(store.take_unreferenced().unwrap().is_empty());

    let second = upload(&mut store, root, Some(b"givre"));
    let new = put(
        &mut store,
        at,
        &values("Givre"),
        Some(&checked(second, b"givre")),
    )
    .unwrap();
    assert_ne!(old, new);
    assert_eq!(store.server_theme_id().unwrap(), Some(new));
    assert_eq!(readable_background(&store, old).unwrap(), None);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"braise")]);

    let bare = put(&mut store, at, &values("Nu"), None).unwrap();
    assert_eq!(readable_background(&store, bare).unwrap(), None);
    assert_eq!(store.storage_usage().unwrap().server_theme_bytes, 0);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"givre")]);
    remove(&mut store, Powers::admin()).unwrap();
    assert_eq!(store.server_theme().unwrap(), None);
    let again = remove(&mut store, Powers::admin()).unwrap_err();
    assert_eq!(code(again), ErrorCode::NotFound);
}

#[test]
fn a_theme_is_replaced_then_removed_on_both_stores() {
    on_both(
        a_theme_is_replaced_then_removed,
        a_theme_is_replaced_then_removed,
    );
}

/// F507: each refusal leaves the theme, its image and the upload as they
/// were; the role comes first, whatever else is wrong.
fn a_refusal_changes_nothing<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let other = session(&mut store, 2);
    let admin = (root, Powers::admin(), Timestamp(5));
    let first = upload(&mut store, root, Some(b"braise"));
    put(
        &mut store,
        admin,
        &values("Braise"),
        Some(&checked(first, b"braise")),
    )
    .unwrap();
    let kept = store.server_theme().unwrap();
    let ready = upload(&mut store, root, Some(b"givre"));
    let waiting = upload(&mut store, root, None);
    let elsewhere = upload(&mut store, other, Some(b"givre"));
    let ready = checked(ready, b"givre");
    let member = (root, Powers::member(), Timestamp(5));
    let late = (root, Powers::admin(), Timestamp(1_000));
    let gone = checked(UploadId::new(99).unwrap(), b"givre");
    for (requester, image, refusal) in [
        (member, &ready, ErrorCode::Forbidden),
        (member, &gone, ErrorCode::Forbidden),
        (admin, &gone, ErrorCode::UnknownUpload),
        (late, &ready, ErrorCode::UnknownUpload),
        (
            admin,
            &checked(elsewhere, b"givre"),
            ErrorCode::UnknownUpload,
        ),
        // Another content than the one that was read.
        (
            admin,
            &checked(ready.upload, b"autre"),
            ErrorCode::UnknownUpload,
        ),
        (
            admin,
            &checked(waiting, b"givre"),
            ErrorCode::UploadIncomplete,
        ),
    ] {
        let refused = put(&mut store, requester, &values("Givre"), Some(image)).unwrap_err();
        assert_eq!(code(refused), refusal);
        assert_eq!(store.server_theme().unwrap(), kept);
    }
    let refused = put(&mut store, member, &values("Givre"), None).unwrap_err();
    assert_eq!(code(refused), ErrorCode::Forbidden);
    let refused = remove(&mut store, Powers::member()).unwrap_err();
    assert_eq!(code(refused), ErrorCode::Forbidden);
    assert_eq!(store.server_theme().unwrap(), kept);
    assert!(store.take_unreferenced().unwrap().is_empty());
    // The upload refused to a member still serves an admin.
    put(&mut store, admin, &values("Givre"), Some(&ready)).unwrap();
}

#[test]
fn a_refusal_changes_nothing_on_both_stores() {
    on_both(a_refusal_changes_nothing, a_refusal_changes_nothing);
}

/// F512, F259: the quota was lowered after the upload: a theme with an image
/// is refused and the previous one stays; one without image adds nothing and
/// passes. The upload counts in no member quota.
fn a_lowered_quota_refuses_an_image<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let at = (root, Powers::admin(), Timestamp(5));
    let id = upload(&mut store, root, Some(b"braise"));
    assert_eq!(store.member_usage(root.user).unwrap(), 0);
    let limit = |store: &mut S, bytes| {
        let limits = StorageLimits {
            total_quota_bytes: QuotaBytes::new(bytes).ok(),
            ..crate::files::default_limits()
        };
        store.set_storage_limits(limits).unwrap();
    };
    limit(&mut store, 5);
    let image = checked(id, b"braise");
    let refused = put(&mut store, at, &values("Braise"), Some(&image)).unwrap_err();
    let scope = disvoice_protocol::QuotaScope::Server;
    assert_eq!(code(refused), ErrorCode::StorageQuotaReached { scope });
    assert_eq!(store.server_theme().unwrap(), None);
    put(&mut store, at, &values("Nu"), None).unwrap();
    limit(&mut store, 6);
    put(&mut store, at, &values("Braise"), Some(&image)).unwrap();
    assert_eq!(store.member_usage(root.user).unwrap(), 0);
}

#[test]
fn a_lowered_quota_refuses_an_image_on_both_stores() {
    on_both(
        a_lowered_quota_refuses_an_image,
        a_lowered_quota_refuses_an_image,
    );
}

/// The image of the theme shares its content with a pending upload: neither
/// takes it from the other.
fn a_shared_content_stays_until_its_last_reference<S: Store>(mut store: S) {
    let root = session(&mut store, 1);
    let at = (root, Powers::admin(), Timestamp(5));
    let first = upload(&mut store, root, Some(b"braise"));
    let second = upload(&mut store, root, Some(b"braise"));
    let old = put(
        &mut store,
        at,
        &values("Braise"),
        Some(&checked(first, b"braise")),
    )
    .unwrap();
    let new = put(
        &mut store,
        at,
        &values("Braise"),
        Some(&checked(second, b"braise")),
    )
    .unwrap();
    assert_ne!(old, new, "the same theme imported again is another one");
    assert!(store.take_unreferenced().unwrap().is_empty());
    let third = upload(&mut store, root, Some(b"braise"));
    remove(&mut store, Powers::admin()).unwrap();
    assert!(store.take_unreferenced().unwrap().is_empty());
    store.remove_uploads(UploadFilter::One(third)).unwrap();
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"braise")]);
}

#[test]
fn a_shared_content_stays_until_its_last_reference_on_both_stores() {
    on_both(
        a_shared_content_stays_until_its_last_reference,
        a_shared_content_stays_until_its_last_reference,
    );
}
