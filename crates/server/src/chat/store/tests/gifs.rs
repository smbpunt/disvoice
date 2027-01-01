//! A GIF of the library sent by `send_gif` (F250, F252): the library state
//! and the presence of the GIF are read again in the transaction of the
//! sending, so that a disable or a removal already done wins.

use disvoice_protocol::{
    FileName, FileSize, GifId, GifLibraryState, GifName, ImageFormat, PixelSize, ThumbnailSize,
    UploadContent, UploadSpec,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::administration::LimitsWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::chat::StoredGif;
use crate::files::{Destination, Part, Signature, UploadDraft};
use crate::gifs::{GifEntry, LibraryAdmin, LibraryRefusal, Removed};
use crate::rights::SessionKey;

fn hash_of(bytes: &[u8]) -> crate::files::BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    crate::files::BlobHash::finish(hasher)
}

/// A GIF received for the library and imported.
fn imported<S: Setup + LibraryAdmin>(store: &mut S, owner: UserId) -> GifEntry {
    let spec = UploadSpec {
        name: FileName::new("chat.gif").unwrap(),
        size: FileSize::new(3).unwrap(),
        content: UploadContent::Image {
            format: ImageFormat::Gif,
            width: PixelSize::new(4).unwrap(),
            height: PixelSize::new(3).unwrap(),
            thumbnail_size: ThumbnailSize::new(3).unwrap(),
        },
    };
    let draft = UploadDraft {
        owner: SessionKey {
            user: owner,
            serial: 1,
        },
        destination: Destination::GifLibrary,
        spec,
        expires_at: Timestamp(10_000),
    };
    let upload = store.insert_upload(&draft).unwrap();
    let parts = [(Part::File, b"gif"), (Part::Thumbnail, b"min")];
    for (part, bytes) in parts {
        let content = (&hash_of(bytes), 3);
        store
            .record_part(upload, part, content, Signature::Gif)
            .unwrap();
    }
    let entry = GifEntry {
        name: GifName::new("chat").unwrap(),
        file: hash_of(b"gif"),
        thumbnail: hash_of(b"min"),
        size: FileSize::new(3).unwrap(),
        width: PixelSize::new(4).unwrap(),
        height: PixelSize::new(3).unwrap(),
    };
    store.import_gif(&entry, Removed::Revive).unwrap();
    entry
}

fn send_gif<S: Store>(
    store: &mut S,
    author: Requester,
    channel: ChannelId,
    entry: &GifEntry,
) -> Result<ChatMessage, ChatError> {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author.user_id,
        body: None,
        created_at: Timestamp(1_000),
        reply_to: None,
    };
    let gif = StoredGif {
        name: FileName::new("chat.gif").unwrap(),
        entry: entry.clone(),
    };
    send(
        store,
        (author.viewer, &Company::default()),
        &draft,
        &MessageFiles::Gif(gif),
    )
    .map(|posted| posted.message)
}

/// The identifier of the only GIF of the library.
trait OnlyGif {
    fn only_gif(&self) -> GifId;
}

impl OnlyGif for MemoryStore {
    fn only_gif(&self) -> GifId {
        self.library_counts().remove(0).1
    }
}

impl OnlyGif for SqliteStore {
    fn only_gif(&self) -> GifId {
        self.library_page(None, None, 1).unwrap().remove(0).item.id
    }
}

fn disabled_or_removed_wins<S>(mut store: S)
where
    S: Setup + LibraryAdmin + LimitsWriter + OnlyGif,
{
    let (alice, _, channel, _) = prepare(&mut store);
    let entry = imported(&mut store, alice);
    let sent = send_gif(&mut store, member(alice), channel, &entry);
    assert!(sent.is_ok(), "{sent:?}");
    store.set_gif_library(GifLibraryState::Disabled).unwrap();
    let disabled = send_gif(&mut store, member(alice), channel, &entry);
    let refused = matches!(disabled, Err(ChatError::Library(LibraryRefusal::Disabled)));
    assert!(refused, "{disabled:?}");
    store.set_gif_library(GifLibraryState::Enabled).unwrap();
    let gif = store.only_gif();
    store.remove_gif(&gif).unwrap();
    let removed = send_gif(&mut store, member(alice), channel, &entry);
    assert!(matches!(removed, Err(ChatError::NotFound)));
}

/// Store with its settings: the library enabled.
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

#[test]
fn disabled_or_removed_wins_in_memory() {
    disabled_or_removed_wins(initialized(MemoryStore::default()));
}

#[test]
fn disabled_or_removed_wins_in_sqlite() {
    disabled_or_removed_wins(initialized(SqliteStore::open_in_memory().unwrap()));
}
