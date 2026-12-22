//! The conditional write and the reuse of the previews (F382, F389, F391,
//! F392), on both storages: memory and SQLite.

use disvoice_protocol::{
    AdminToken, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, FilePolicy,
    HistoryMode, MessageBody, Nickname, Position, PreviewHost, PreviewPixels, PreviewTitle,
    PublicKey, QuotaBytes, Retention, ServerName, StorageLimits, UserId,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::administration::LimitsWriter;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::chat::{MessageDraft, MessageWriter};
use crate::files::BlobIndex;
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::link_preview::settings::{PreviewSettings, PreviewSettingsWriter};
use crate::link_preview::stored::{StoredContent, StoredPicture};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Setup:
    PreviewStore
    + PreviewRemover
    + PreviewSettingsWriter
    + BootstrapStore
    + UserWriter
    + ChannelWriter
    + MessageWriter
    + LimitsWriter
    + BlobIndex
{
    fn previews(&mut self, state: FeatureState) {
        self.set_preview_state(state).unwrap();
    }
}

impl Setup for MemoryStore {}

impl Setup for SqliteStore {}

fn hash_of(bytes: &[u8]) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    BlobHash::finish(hasher)
}

/// An initialized store, one member, one channel of formatting
/// `formatting`.
fn prepare<S: Setup>(store: &mut S, formatting: ChannelFormatting) -> (UserId, ChannelId) {
    let settings = InitialSettings {
        name: ServerName::new("Serveur").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    store
        .initialize(&settings, &InitialLayout::default())
        .unwrap();
    let alice = store
        .create_user(
            &PublicKey::from_bytes([1; 32]),
            &Nickname::new("alice").unwrap(),
            Timestamp(0),
        )
        .unwrap();
    let draft = ChannelDraft {
        category_id: None,
        name: ChannelName::new("liens").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::Full,
        audience: ChannelAudience::Everyone,
        formatting,
        files: FilePolicy::default(),
        keep_files: Retention::default(),
        keep_messages: Retention::default(),
    };
    (alice.id, store.insert_channel(&draft).unwrap())
}

fn send<S: Setup>(store: &mut S, (author, channel): (UserId, ChannelId), text: &str) -> MessageId {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author,
        body: Some(MessageBody::new(text).unwrap()),
        created_at: Timestamp(1_000),
        reply_to: None,
    };
    store.insert_message(&draft).unwrap()
}

fn url(text: &str) -> PreviewUrl {
    PreviewUrl::new(text).unwrap()
}

fn picture(id: &str, content: &[u8], side: u64) -> StoredPicture {
    StoredPicture {
        id: PreviewPictureId::new(id).unwrap(),
        hash: hash_of(content),
        size: u64::try_from(content.len()).unwrap(),
        width: PreviewPixels::new(side).unwrap(),
        height: PreviewPixels::new(side).unwrap(),
    }
}

fn page(address: &str, loaded_at: i64, thumbnail: Option<StoredPicture>) -> StoredPreview {
    StoredPreview {
        address: PreviewAddress::new(address).unwrap(),
        host: PreviewHost::new("a.example").unwrap(),
        loaded_at: Timestamp(loaded_at),
        content: StoredContent::Page {
            site_name: None,
            title: PreviewTitle::new("Titre").unwrap(),
            description: None,
            thumbnail,
        },
    }
}

fn image(address: &str) -> StoredPreview {
    StoredPreview {
        address: PreviewAddress::new(address).unwrap(),
        host: PreviewHost::new("a.example").unwrap(),
        loaded_at: Timestamp(0),
        content: StoredContent::Image {
            thumbnail: picture("t1", &[1; 20], 400),
            picture: picture("p1", &[2; 20], 1600),
        },
    }
}

fn written_preview(written: &Written) -> &LinkPreview {
    match written {
        Written::Added { preview, .. } => preview,
        Written::Discarded(why) => panic!("discarded: {why:?}"),
    }
}

/// F391: the preview of the first link outside code is written, then goes
/// with the message; a second one is discarded.
fn the_preview_goes_with_its_message<S: Setup>(mut store: S) {
    let place = prepare(&mut store, ChannelFormatting::Enabled);
    let text = "`https://code.example/` https://a.example/x";
    let id = send(&mut store, place, text);
    let link = url("https://a.example/x");
    let thumbnail = picture("t1", b"thumbnail", 40);
    let first = page("https://a.example/x", 5, Some(thumbnail));
    let written = write(&mut store, id, &link, first.clone()).unwrap();
    assert_eq!(written_preview(&written).url(), &link);
    let message = store.message(id).unwrap().unwrap();
    assert_eq!(
        message.link_preview.as_ref(),
        Some(written_preview(&written))
    );
    assert!(store.holds_preview_pictures(id).unwrap());
    let again = write(&mut store, id, &link, first).unwrap();
    assert_eq!(again, Written::Discarded(Discarded::AlreadyDecided));
    let owner = store
        .preview_picture(&PreviewPictureId::new("t1").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!((owner.message, owner.channel), (id, place.1));
}

#[test]
fn the_preview_goes_with_its_message_in_memory() {
    the_preview_goes_with_its_message(MemoryStore::default());
}

#[test]
fn the_preview_goes_with_its_message_in_sqlite() {
    the_preview_goes_with_its_message(SqliteStore::open_in_memory().unwrap());
}

/// F382, F391: a preview whose message is gone, whose first link is not
/// that one (code; formatting disabled), or obtained after the previews
/// were disabled, is not written; disabled, a preview no longer goes with
/// its message.
fn a_preview_is_written_only_if_it_still_applies<S: Setup>(mut store: S) {
    let place = prepare(&mut store, ChannelFormatting::Disabled);
    let text = "`https://code.example/` https://a.example/x";
    let id = send(&mut store, place, text);
    let preview = || page("https://a.example/x", 5, None);
    let changed = write(&mut store, id, &url("https://a.example/x"), preview()).unwrap();
    assert_eq!(changed, Written::Discarded(Discarded::LinkChanged));
    store.previews(FeatureState::Disabled);
    let code = url("https://code.example/");
    let disabled = write(&mut store, id, &code, preview()).unwrap();
    assert_eq!(disabled, Written::Discarded(Discarded::Disabled));
    store.previews(FeatureState::Enabled);
    written_preview(&write(&mut store, id, &code, preview()).unwrap());
    store.previews(FeatureState::Disabled);
    assert_eq!(store.message(id).unwrap().unwrap().link_preview, None);
    store.previews(FeatureState::Enabled);
    let unknown = MessageId::new(999).unwrap();
    let gone = write(&mut store, unknown, &code, preview()).unwrap();
    assert_eq!(gone, Written::Discarded(Discarded::Deleted));
}

#[test]
fn a_preview_is_written_only_if_it_still_applies_in_memory() {
    a_preview_is_written_only_if_it_still_applies(MemoryStore::default());
}

#[test]
fn a_preview_is_written_only_if_it_still_applies_in_sqlite() {
    a_preview_is_written_only_if_it_still_applies(SqliteStore::open_in_memory().unwrap());
}

/// F389: the total quota reached, a card comes without its thumbnail and
/// a direct link to an image has no preview; a content already stored
/// adds nothing. The contents left out stay known, without reference, for
/// the sweep to erase them from the disk.
fn the_total_quota_keeps_the_pictures_out<S: Setup>(mut store: S) {
    let place = prepare(&mut store, ChannelFormatting::Enabled);
    let limits = StorageLimits {
        total_quota_bytes: Some(QuotaBytes::new(30).unwrap()),
        ..crate::files::default_limits()
    };
    store.set_storage_limits(limits).unwrap();
    let card = send(&mut store, place, "https://a.example/x");
    let big = picture("t1", &[7; 31], 40);
    let preview = page("https://a.example/x", 5, Some(big));
    let written = write(&mut store, card, &url("https://a.example/x"), preview).unwrap();
    let kept = written_preview(&written).content().clone();
    assert!(matches!(
        kept,
        disvoice_protocol::PreviewContent::Page {
            thumbnail: None,
            ..
        }
    ));
    let direct = send(&mut store, place, "https://a.example/y.png");
    let link = url("https://a.example/y.png");
    let refused = write(&mut store, direct, &link, image("https://a.example/y.png")).unwrap();
    assert_eq!(refused, Written::Discarded(Discarded::Quota));
    let left = store.take_unreferenced().unwrap();
    assert!(left.contains(&hash_of(&[7; 31])), "{left:?}");
    assert!(store.take_unreferenced().unwrap().is_empty());
}

#[test]
fn the_total_quota_keeps_the_pictures_out_in_memory() {
    the_total_quota_keeps_the_pictures_out(MemoryStore::default());
}

#[test]
fn the_total_quota_keeps_the_pictures_out_in_sqlite() {
    the_total_quota_keeps_the_pictures_out(SqliteStore::open_in_memory().unwrap());
}

/// F392: the newest shown preview of the same address loaded less than 24
/// hours before is reused, with new picture identifiers, the same
/// contents; the contents leave with the last message.
fn a_recent_preview_is_reused<S: Setup>(mut store: S) {
    let place = prepare(&mut store, ChannelFormatting::Enabled);
    let address = PreviewAddress::new("https://a.example/x").unwrap();
    let first = send(&mut store, place, "https://a.example/x");
    let thumbnail = picture("t1", b"thumbnail", 40);
    let loaded = page("https://a.example/x", 10_000, Some(thumbnail));
    write(&mut store, first, &url("https://a.example/x"), loaded).unwrap();
    assert!(
        reusable(&store, &address, Timestamp(10_000 + REUSE_MS))
            .unwrap()
            .is_none()
    );
    let found = reusable(&store, &address, Timestamp(10_000 + REUSE_MS - 1))
        .unwrap()
        .unwrap();
    let renamed = found.clone().renamed().unwrap();
    let second = send(&mut store, place, "voir HTTPS://a.example/x");
    let link = url("HTTPS://a.example/x");
    let written = write(&mut store, second, &link, renamed.clone()).unwrap();
    assert_eq!(written_preview(&written).url(), &link);
    let ids = |preview: &StoredPreview| {
        let pictures = preview.content.pictures();
        pictures
            .iter()
            .map(|p| (p.id.clone(), p.hash.clone()))
            .collect::<Vec<_>>()
    };
    let (before, after) = (ids(&found), ids(&renamed));
    assert_ne!(before[0].0, after[0].0);
    assert_eq!(before[0].1, after[0].1);
    store.delete_message(first).unwrap();
    assert!(store.take_unreferenced().unwrap().is_empty());
    store.delete_message(second).unwrap();
    assert_eq!(store.take_unreferenced().unwrap(), [before[0].1.clone()]);
}

#[test]
fn a_recent_preview_is_reused_in_memory() {
    a_recent_preview_is_reused(MemoryStore::default());
}

#[test]
fn a_recent_preview_is_reused_in_sqlite() {
    a_recent_preview_is_reused(SqliteStore::open_in_memory().unwrap());
}

/// F392, F394: a removed preview keeps its link and its state only: its
/// pictures lose their reference, it is neither reused nor written again,
/// and it no longer goes with its message.
fn a_removed_preview_never_comes_back<S: Setup>(mut store: S) {
    let place = prepare(&mut store, ChannelFormatting::Enabled);
    let id = send(&mut store, place, "https://a.example/x");
    let link = url("https://a.example/x");
    let thumbnail = picture("t1", b"thumbnail", 40);
    let first = page("https://a.example/x", 5, Some(thumbnail));
    write(&mut store, id, &link, first).unwrap();
    store.remove_preview(id).unwrap();
    assert!(!store.holds_preview_pictures(id).unwrap());
    let picture_id = PreviewPictureId::new("t1").unwrap();
    assert_eq!(store.preview_picture(&picture_id).unwrap(), None);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"thumbnail")]);
    assert_eq!(store.message(id).unwrap().unwrap().link_preview, None);
    let subject = store.preview_subject(id).unwrap().unwrap();
    assert_eq!(subject.link, Some(link.clone()));
    assert_eq!(subject.preview, Some(PreviewState::Removed));
    let address = PreviewAddress::new("https://a.example/x").unwrap();
    assert!(reusable(&store, &address, Timestamp(6)).unwrap().is_none());
    let again = write(&mut store, id, &link, page("https://a.example/x", 5, None)).unwrap();
    assert_eq!(again, Written::Discarded(Discarded::AlreadyDecided));
    store.forget_preview(id).unwrap();
    assert_eq!(store.preview_subject(id).unwrap().unwrap().preview, None);
    written_preview(&write(&mut store, id, &link, page("https://a.example/x", 7, None)).unwrap());
}

#[test]
fn a_removed_preview_never_comes_back_in_memory() {
    a_removed_preview_never_comes_back(MemoryStore::default());
}

#[test]
fn a_removed_preview_never_comes_back_in_sqlite() {
    a_removed_preview_never_comes_back(SqliteStore::open_in_memory().unwrap());
}

/// F398, F399: the settings are kept, both lists in their order, and the
/// state alone changes nothing stored.
fn the_settings_are_kept<S: Setup>(mut store: S) {
    prepare(&mut store, ChannelFormatting::Enabled);
    assert_eq!(
        store.preview_settings().unwrap(),
        PreviewSettings::default()
    );
    let domain = |name: &str| disvoice_protocol::PreviewDomain::new(name).unwrap();
    let lists = super::super::domains::DomainLists {
        allowed: disvoice_protocol::PreviewDomains::new(vec![
            domain("b.example"),
            domain("a.example"),
        ])
        .unwrap(),
        blocked: disvoice_protocol::PreviewDomains::new(vec![domain("a.example")]).unwrap(),
    };
    store.set_preview_domains(&lists).unwrap();
    store.previews(FeatureState::Disabled);
    let kept = store.preview_settings().unwrap();
    assert_eq!(kept, PreviewSettings::new(FeatureState::Disabled, lists));
    store
        .set_preview_domains(&super::super::domains::DomainLists::default())
        .unwrap();
    assert_eq!(
        store.preview_settings().unwrap().domains(),
        &Default::default()
    );
}

#[test]
fn the_settings_are_kept_in_memory() {
    the_settings_are_kept(MemoryStore::default());
}

#[test]
fn the_settings_are_kept_in_sqlite() {
    the_settings_are_kept(SqliteStore::open_in_memory().unwrap());
}
