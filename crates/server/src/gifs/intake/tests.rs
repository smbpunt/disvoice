use disvoice_protocol::{
    ChannelAudience, GifId, HistoryMode, ImageFormat, ThumbnailSize, Timestamp, UploadId,
    UploadSpec,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::files::Destination;
use crate::gifs::{LibraryAdmin, Presence, Removed};
use crate::rights::SessionKey;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

fn name(text: &str) -> Option<String> {
    gif_name(&FileName::new(text).unwrap()).map(|name| name.as_str().to_owned())
}

#[test]
fn a_gif_is_named_after_its_file_without_the_extension() {
    assert_eq!(name("chat.gif").as_deref(), Some("chat"));
    assert_eq!(name("a.b.gif").as_deref(), Some("a.b"));
    assert_eq!(name("sans extension").as_deref(), Some("sans extension"));
    assert_eq!(
        name(".gif").as_deref(),
        Some(".gif"),
        "nothing before the dot"
    );
    assert_eq!(name("chat .gif").as_deref(), Some("chat"));
    let long = format!("{}.gif", "é".repeat(MAX_NAME_CHARS + 5));
    assert_eq!(name(&long).unwrap().chars().count(), MAX_NAME_CHARS);
    let sent = file_name(&GifName::new("chat").unwrap()).unwrap();
    assert_eq!(sent.as_str(), "chat.gif");
}

/// F274: a GIF of a sub-folder of the drop folder is sent under the name of
/// its file, the sub-folder left out (a file name holds no `/`).
#[test]
fn a_gif_of_a_sub_folder_is_sent_under_its_file_name() {
    let sent = |text: &str| file_name(&GifName::new(text).unwrap()).unwrap();
    assert_eq!(sent("memes/chat-qui-danse").as_str(), "chat-qui-danse.gif");
    assert_eq!(sent("a/b/c").as_str(), "c.gif");
    assert_eq!(sent("memes/").as_str(), "GIF.gif");
}

fn hash_of(text: &str) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    BlobHash::finish(hasher)
}

fn upload(format: ImageFormat, signature: Signature) -> PendingUpload {
    PendingUpload {
        id: UploadId::new(1).unwrap(),
        owner: SessionKey {
            user: disvoice_protocol::UserId::new(1).unwrap(),
            serial: 1,
        },
        destination: Destination::GifLibrary,
        spec: UploadSpec {
            name: FileName::new("chat.gif").unwrap(),
            size: FileSize::new(10).unwrap(),
            content: UploadContent::Image {
                format,
                width: PixelSize::new(4).unwrap(),
                height: PixelSize::new(3).unwrap(),
                thumbnail_size: ThumbnailSize::new(2).unwrap(),
            },
        },
        file: Some(hash_of("file")),
        signature,
        thumbnail: Some(hash_of("thumbnail")),
        expires_at: Timestamp(10),
    }
}

#[test]
fn only_a_gif_by_signature_and_by_announce_enters() {
    let named = || GifName::new("chat").unwrap();
    let gif = upload(ImageFormat::Gif, Signature::Gif);
    let entry = entry_of_upload(&gif, named()).unwrap();
    assert_eq!((entry.file, entry.size.get()), (hash_of("file"), 10));
    let renamed = upload(ImageFormat::Gif, Signature::Other);
    assert!(
        entry_of_upload(&renamed, named()).is_none(),
        "extension only"
    );
    let png = upload(ImageFormat::Png, Signature::Gif);
    assert!(entry_of_upload(&png, named()).is_none());
    let mut file = upload(ImageFormat::Gif, Signature::Gif);
    file.spec.content = UploadContent::File;
    assert!(entry_of_upload(&file, named()).is_none());
    let mut waiting = upload(ImageFormat::Gif, Signature::Gif);
    waiting.thumbnail = None;
    assert!(entry_of_upload(&waiting, named()).is_none());
}

#[test]
fn only_open_channels_feed_an_enabled_library() {
    let policy = |audience| ChannelPolicy {
        audience,
        history: HistoryMode::Full,
        place: crate::rights::Place::Layout,
    };
    let open = policy(ChannelAudience::Everyone);
    assert!(feeds(open, GifLibraryState::Enabled));
    assert!(!feeds(open, GifLibraryState::Disabled));
    assert!(!feeds(
        policy(ChannelAudience::Admins),
        GifLibraryState::Enabled
    ));
}

/// The GIFs of the library of a store, by name: identifier and sends.
trait Counts: GifIntake + LibraryAdmin {
    fn counts(&self) -> Vec<(String, GifId, u64)>;
}

impl Counts for MemoryStore {
    fn counts(&self) -> Vec<(String, GifId, u64)> {
        self.library_counts()
    }
}

impl Counts for SqliteStore {
    fn counts(&self) -> Vec<(String, GifId, u64)> {
        let all = self.library_page(None, None, 1000).unwrap();
        let counts = all.into_iter().map(|ranked| {
            let item = ranked.item;
            (item.name.as_str().to_owned(), item.id, ranked.sends)
        });
        counts.collect()
    }
}

fn entry(name: &str, content: &str) -> GifEntry {
    GifEntry {
        name: GifName::new(name).unwrap(),
        file: hash_of(content),
        thumbnail: hash_of(&format!("{content} thumbnail")),
        size: FileSize::new(10).unwrap(),
        width: PixelSize::new(4).unwrap(),
        height: PixelSize::new(3).unwrap(),
    }
}

fn names_and_sends<S: Counts>(store: &S) -> Vec<(String, u64)> {
    let counts = store.counts().into_iter();
    counts.map(|(name, _, sends)| (name, sends)).collect()
}

/// Sent twice under two names: one entry, first name, two sends. Removed
/// then sent, or dropped in the folder: stays out. Imported: back, its
/// count kept.
fn one_entry_per_content<S: Counts>(mut store: S) {
    store.admit_gif(&entry("chat", "a")).unwrap();
    store.admit_gif(&entry("autre nom", "a")).unwrap();
    assert_eq!(names_and_sends(&store), [("chat".to_owned(), 2)]);
    let id = store.counts()[0].1.clone();
    assert_eq!(store.remove_gif(&id).unwrap(), Presence::Found);
    assert_eq!(store.remove_gif(&id).unwrap(), Presence::Missing);
    store.admit_gif(&entry("chat", "a")).unwrap();
    assert!(
        store.counts().is_empty(),
        "a removed GIF does not come back alone"
    );
    store
        .import_gif(&entry("déposé", "a"), Removed::StaysOut)
        .unwrap();
    assert!(store.counts().is_empty(), "nor from the drop folder (F274)");
    store
        .import_gif(&entry("revenu", "a"), Removed::Revive)
        .unwrap();
    assert_eq!(names_and_sends(&store), [("revenu".to_owned(), 2)]);
    store
        .import_gif(&entry("ignoré", "a"), Removed::Revive)
        .unwrap();
    assert_eq!(names_and_sends(&store), [("revenu".to_owned(), 2)]);
    store
        .import_gif(&entry("importé", "b"), Removed::Revive)
        .unwrap();
    let renamed = GifName::new("renommé").unwrap();
    let new = store.counts()[1].1.clone();
    assert_eq!(store.rename_gif(&new, &renamed).unwrap(), Presence::Found);
    let expected = [("revenu".to_owned(), 2), ("renommé".to_owned(), 0)];
    assert_eq!(names_and_sends(&store), expected);
}

#[test]
fn one_entry_per_content_in_memory() {
    one_entry_per_content(MemoryStore::default());
}

#[test]
fn one_entry_per_content_in_sqlite() {
    one_entry_per_content(SqliteStore::open_in_memory().unwrap());
}
