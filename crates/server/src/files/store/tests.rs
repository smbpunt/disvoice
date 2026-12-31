//! Each scenario runs on both storages: memory and SQLite.

use disvoice_protocol::{
    BeginUpload, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, ErrorCode, FileName,
    FilePolicy, FileSize, HistoryMode, ImageFormat, MAX_PENDING_UPLOADS, Nickname, PixelSize,
    Position, PublicKey, ThumbnailSize, UploadContent, UploadTarget,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::chat::{AttachmentWriter, MessageDraft, MessageWriter};
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::rights::HistoryFloor;
use crate::rights::Powers;
use crate::server_info::SettingsStore;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    ChannelLookup
    + FileReader
    + UploadReader
    + UploadWriter
    + BlobIndex
    + AttachmentWriter
    + MessageWriter
    + UserWriter
    + ChannelWriter
    + UsageReader
    + SettingsStore
    + crate::administration::LimitsWriter
    + Atomic
{
}
impl<S> Store for S where
    S: ChannelLookup
        + FileReader
        + UploadReader
        + UploadWriter
        + BlobIndex
        + AttachmentWriter
        + MessageWriter
        + UserWriter
        + ChannelWriter
        + UsageReader
        + SettingsStore
        + crate::administration::LimitsWriter
        + Atomic
{
}

/// Store with its settings (10 MiB per file, no quota) and no channel.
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

fn channel<S: Store>(store: &mut S, audience: ChannelAudience, files: FilePolicy) -> ChannelId {
    channel_with(store, audience, files, HistoryMode::Full)
}

fn channel_with<S: Store>(
    store: &mut S,
    audience: ChannelAudience,
    files: FilePolicy,
    history: HistoryMode,
) -> ChannelId {
    let draft = ChannelDraft {
        category_id: None,
        name: ChannelName::new("salon").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history,
        audience,
        formatting: ChannelFormatting::Enabled,
        files,
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    };
    store.insert_channel(&draft).unwrap()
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

fn as_member(owner: SessionKey) -> (SessionKey, Powers) {
    (owner, Powers::member())
}

fn viewer(powers: Powers) -> Viewer {
    Viewer::new(powers, HistoryFloor::default())
}

fn spec(size: u64, image: bool) -> UploadSpec {
    let content = match image {
        false => UploadContent::File,
        true => UploadContent::Image {
            format: ImageFormat::Png,
            width: PixelSize::new(4).unwrap(),
            height: PixelSize::new(2).unwrap(),
            thumbnail_size: ThumbnailSize::new(3).unwrap(),
        },
    };
    UploadSpec {
        name: FileName::new("photo.png").unwrap(),
        size: FileSize::new(size).unwrap(),
        content,
    }
}

fn request(channel_id: ChannelId, size: u64, image: bool) -> BeginUpload {
    BeginUpload::new(UploadTarget::Channel { channel_id }, spec(size, image)).unwrap()
}

fn begin_as<S: Store>(
    store: &mut S,
    (owner, powers): (SessionKey, Powers),
    request: BeginUpload,
) -> Result<UploadId, BeginError> {
    begin(store, (owner, viewer(powers)), request, Timestamp(0))
}

fn begin_checks_right_then_size_then_count<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let admins = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Admins);
    let nobody = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Nobody);
    let reserved = channel(&mut store, ChannelAudience::Admins, FilePolicy::Everyone);
    let member = as_member(alice);
    let admin = (alice, Powers::admin());
    assert!(begin_as(&mut store, member, request(open, 1, false)).is_ok());
    let refused = |result: Result<UploadId, BeginError>| ErrorCode::from(result.unwrap_err());
    let denied = begin_as(&mut store, member, request(admins, 1, false));
    assert_eq!(refused(denied), ErrorCode::FilesNotAllowed);
    assert!(begin_as(&mut store, admin, request(admins, 1, false)).is_ok());
    let closed = begin_as(&mut store, admin, request(nobody, 1, false));
    assert_eq!(refused(closed), ErrorCode::FilesNotAllowed);
    // Right before size: a reserved channel is unknown to a member.
    let hidden = begin_as(
        &mut store,
        member,
        request(reserved, disvoice_protocol::MAX_FILE_BYTES, false),
    );
    assert_eq!(refused(hidden), ErrorCode::NotFound);
    let nowhere = ChannelId::new(99).unwrap();
    let unknown = begin_as(&mut store, member, request(nowhere, 1, false));
    assert_eq!(refused(unknown), ErrorCode::NotFound);
    let large = begin_as(
        &mut store,
        member,
        request(open, 10 * 1024 * 1024 + 1, false),
    );
    assert!(matches!(refused(large), ErrorCode::FileTooLarge { .. }));
    // The library: admins only, then a GIF image only (F251).
    let gifs = BeginUpload::new(UploadTarget::GifLibrary, spec(1, true)).unwrap();
    let member_gif = begin_as(&mut store, member, gifs.clone());
    assert_eq!(refused(member_gif), ErrorCode::Forbidden);
    assert_eq!(
        refused(begin_as(&mut store, admin, gifs)),
        ErrorCode::NotAGif
    );
    ten_uploads_wait_at_most(store, alice, open);
}

/// Two uploads are accepted so far: 8 more reach the limit, the 11th is
/// refused; another session has its own 10.
fn ten_uploads_wait_at_most<S: Store>(mut store: S, alice: SessionKey, open: ChannelId) {
    let member = as_member(alice);
    let refused = |result: Result<UploadId, BeginError>| ErrorCode::from(result.unwrap_err());
    for _ in 2..MAX_PENDING_UPLOADS {
        assert!(begin_as(&mut store, member, request(open, 1, false)).is_ok());
    }
    let eleventh = begin_as(&mut store, member, request(open, 1, false));
    assert_eq!(refused(eleventh), ErrorCode::TooManyUploads);
    let other = as_member(SessionKey { serial: 2, ..alice });
    assert!(begin_as(&mut store, other, request(open, 1, false)).is_ok());
}

#[test]
fn begin_checks_right_then_size_then_count_on_both_stores() {
    on_both(
        begin_checks_right_then_size_then_count,
        begin_checks_right_then_size_then_count,
    );
}

fn parts_are_received_once_by_their_session<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let bob = session(&mut store, 2);
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let file = begin_as(&mut store, as_member(alice), request(open, 5, false)).unwrap();
    let image = begin_as(&mut store, as_member(alice), request(open, 5, true)).unwrap();
    assert_eq!(
        writable_part(&store, (alice, Timestamp(0)), file, Part::File).unwrap(),
        5
    );
    let thumbnail = writable_part(&store, (alice, Timestamp(0)), file, Part::Thumbnail);
    assert!(matches!(thumbnail, Err(PartRefusal::NotFound)));
    assert_eq!(
        writable_part(&store, (alice, Timestamp(0)), image, Part::Thumbnail).unwrap(),
        3
    );
    let foreign = writable_part(&store, (bob, Timestamp(0)), file, Part::File);
    assert!(matches!(foreign, Err(PartRefusal::NotFound)));
    let at = |store: &S, (caller, now), destination, id| {
        ready_upload(store, (caller, Timestamp(now)), destination, id).unwrap()
    };
    let here = Destination::Channel(open);
    let ready = |store: &S, id| at(store, (alice, 0), here, id);
    assert_eq!(ready(&store, image).err(), Some(UploadUse::Incomplete));
    record(&mut store, image, Part::File, b"image");
    assert_eq!(ready(&store, image).err(), Some(UploadUse::Incomplete));
    record(&mut store, image, Part::Thumbnail, b"min");
    assert!(ready(&store, image).is_ok());
    let again = writable_part(&store, (alice, Timestamp(0)), image, Part::File);
    assert!(matches!(again, Err(PartRefusal::Conflict)));
    // Of another session, another channel or the library: unknown.
    let elsewhere = Destination::Channel(ChannelId::new(99).unwrap());
    let unknown = Some(UploadUse::Unknown);
    assert_eq!(at(&store, (alice, 0), elsewhere, image).err(), unknown);
    let library = at(&store, (alice, 0), Destination::GifLibrary, image);
    assert_eq!(library.err(), unknown);
    assert_eq!(at(&store, (bob, 0), here, image).err(), unknown);
    // F233: usable until its 10 minutes are over, sweep or not.
    let ttl = i64::try_from(disvoice_protocol::UPLOAD_TTL_SECS * 1000).unwrap();
    assert!(at(&store, (alice, ttl - 1), here, image).is_ok());
    let late = at(&store, (alice, ttl), here, image);
    assert_eq!(late.err(), Some(UploadUse::Unknown));
    let late = writable_part(&store, (alice, Timestamp(ttl)), file, Part::File);
    assert!(matches!(late, Err(PartRefusal::NotFound)));
}

#[test]
fn parts_are_received_once_by_their_session_on_both_stores() {
    on_both(
        parts_are_received_once_by_their_session,
        parts_are_received_once_by_their_session,
    );
}

/// Records part `part` of `upload` as received with `bytes`.
fn record<S: Store>(store: &mut S, upload: UploadId, part: Part, bytes: &[u8]) {
    let size = bytes.len() as u64;
    let content = (&hash_of(bytes), size);
    store
        .record_part(upload, part, content, Signature::Other)
        .unwrap();
}

fn post_file<S: Store>(
    store: &mut S,
    owner: SessionKey,
    channel: ChannelId,
    bytes: &[u8],
) -> MessageId {
    let size = bytes.len() as u64;
    let by = (owner, Powers::admin());
    let upload = begin_as(store, by, request(channel, size, false)).unwrap();
    record(store, upload, Part::File, bytes);
    let draft = MessageDraft {
        channel_id: channel,
        author_id: owner.user,
        body: None,
        created_at: Timestamp(0),
        reply_to: None,
    };
    let message = store.insert_message(&draft).unwrap();
    store.attach(message, &[upload]).unwrap();
    message
}

fn contents_leave_with_their_last_reference<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let first = post_file(&mut store, alice, open, b"same");
    let second = post_file(&mut store, alice, open, b"same");
    let cancelled = begin_as(&mut store, as_member(alice), request(open, 4, false)).unwrap();
    record(&mut store, cancelled, Part::File, b"gone");
    assert!(store.take_unreferenced().unwrap().is_empty());
    let bob = SessionKey { serial: 2, ..alice };
    assert!(cancel(&mut store, bob, cancelled).unwrap().is_empty());
    assert_eq!(cancel(&mut store, alice, cancelled).unwrap(), [cancelled]);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"gone")]);
    store.delete_message(first).unwrap();
    assert!(
        store.take_unreferenced().unwrap().is_empty(),
        "second still holds it"
    );
    store.delete_message(second).unwrap();
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"same")]);
    assert!(store.blob_hashes().unwrap().is_empty());
}

#[test]
fn contents_leave_with_their_last_reference_on_both_stores() {
    on_both(
        contents_leave_with_their_last_reference,
        contents_leave_with_their_last_reference,
    );
}

fn a_file_is_read_like_its_message<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let reserved = channel(&mut store, ChannelAudience::Admins, FilePolicy::Everyone);
    post_file(&mut store, alice, open, b"public");
    post_file(&mut store, alice, reserved, b"secret");
    let (public, secret) = (FileId::new(1).unwrap(), FileId::new(2).unwrap());
    let member = viewer(Powers::member());
    let read = |store: &S, viewer, id| {
        readable_file(store, (alice.user, viewer), (id, Part::File), Timestamp(0)).unwrap()
    };
    assert_eq!(read(&store, member, public), Some(hash_of(b"public")));
    assert_eq!(read(&store, member, secret), None);
    assert_eq!(
        read(&store, viewer(Powers::admin()), secret),
        Some(hash_of(b"secret"))
    );
    let guest = Viewer {
        guest: Some(reserved),
        ..member
    };
    assert_eq!(read(&store, guest, secret), None, "a guest reads no chat");
    // Message 3 of a "since arrival" channel: under the floor of who arrived
    // after it.
    let since_join = channel_with(
        &mut store,
        ChannelAudience::Everyone,
        FilePolicy::Everyone,
        HistoryMode::SinceJoin,
    );
    post_file(&mut store, alice, since_join, b"old");
    let old = FileId::new(3).unwrap();
    assert_eq!(
        read(
            &store,
            Viewer::new(Powers::member(), HistoryFloor::new(3)),
            old
        ),
        None
    );
    assert_eq!(
        read(
            &store,
            Viewer::new(Powers::member(), HistoryFloor::new(2)),
            old
        ),
        Some(hash_of(b"old"))
    );
    assert_eq!(read(&store, member, FileId::new(9).unwrap()), None);
    let thumbnail = readable_file(
        &store,
        (alice.user, member),
        (public, Part::Thumbnail),
        Timestamp(0),
    )
    .unwrap();
    assert_eq!(thumbnail, None);
}

#[test]
fn a_file_is_read_like_its_message_on_both_stores() {
    on_both(
        a_file_is_read_like_its_message,
        a_file_is_read_like_its_message,
    );
}

mod pending;
