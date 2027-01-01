//! Which uploads new rights cut, on both storages.

use std::time::Duration;

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, ChannelAction, ChannelId, ChannelType, FileName, FileSize,
    ImageFormat, Nickname, PixelSize, PublicKey, ThumbnailSize, Timestamp, UploadContent, UploadId,
    UploadSpec, UserId,
};
use sha2::{Digest, Sha256};

use super::super::store::{Part, PartRefusal, UploadDraft, start_part};
use super::super::{BlobHash, Signature};
use super::*;
use crate::auth::login::UserWriter;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, full_draft, lists, open_layout};
use crate::layout::ChannelWriter;
use crate::rights::fixtures::{EVERYONE, Rank};
use crate::rights::{SessionKey, table_of};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store: UploadReader + UploadWriter + UserWriter + ChannelWriter {}
impl<S: UploadReader + UploadWriter + UserWriter + ChannelWriter> Store for S {}

/// Two users, alice then bob, and a channel.
fn people<S: Store>(store: &mut S) -> ([UserId; 2], ChannelId) {
    let users = [1, 2].map(|key| {
        let nickname = Nickname::new(format!("user{key}")).unwrap();
        let key = PublicKey::from_bytes([key; 32]);
        let user = store.create_user(&key, &nickname, Timestamp(0)).unwrap();
        user.id
    });
    let draft = full_draft("salon", OwnSettings::default());
    (users, store.insert_channel(&draft).unwrap())
}

fn begun<S: Store>(store: &mut S, user: UserId, destination: Destination) -> UploadId {
    let size = PixelSize::new(10).unwrap();
    let content = match destination {
        Destination::Avatar => UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(10).unwrap(),
        },
        _ => UploadContent::Image {
            format: ImageFormat::Png,
            width: size,
            height: size,
            thumbnail_size: ThumbnailSize::new(3).unwrap(),
        },
    };
    let draft = UploadDraft {
        owner: SessionKey { user, serial: 1 },
        destination,
        spec: UploadSpec {
            name: FileName::new("a.png").unwrap(),
            size: FileSize::new(3).unwrap(),
            content,
        },
        expires_at: Timestamp(1_000),
    };
    store.insert_upload(&draft).unwrap()
}

fn pending<S: Store>(store: &S) -> Vec<UploadId> {
    let mut ids: Vec<_> = store.uploads().unwrap().iter().map(|one| one.id).collect();
    ids.sort_unstable();
    ids
}

/// Alice is a member, bob an admin; who does `action` in this channel.
fn table(
    revision: u64,
    place: ChannelId,
    (action, roles): (ChannelAction, &[u64]),
) -> Arc<RightsTable> {
    let own = lists(&[(action, roles)]);
    let layout = open_layout(vec![channel(place.get(), ChannelType::Text, own)]);
    let ranks = [(1, Rank::Member), (2, Rank::Admin)];
    table_of(revision, &ranks, layout)
}

/// Any content.
fn empty() -> BlobHash {
    BlobHash::finish(Sha256::new())
}

/// `upload` is received whole, or only its file.
fn received<S: Store>(store: &mut S, upload: UploadId, parts: &[Part]) {
    for part in parts {
        let recorded = store.record_part(upload, *part, (&empty(), 3), Signature::Other);
        assert!(recorded.unwrap());
    }
}

/// F607: seeing, writing or sending files lost cuts what alice is sending there,
/// begun or received in part, and nothing else; another right cuts nothing.
async fn a_lost_right_cuts_what_it_allowed<S: Store>(mut store: S) {
    let ([alice, bob], place) = people(&mut store);
    let transfers = Transfers::default();
    let (cuts, mut freed) = UploadCuts::new(transfers.clone());
    let there = Destination::Channel(place);
    let of_bob = begun(&mut store, bob, there);
    let photo = begun(&mut store, alice, Destination::Avatar);
    let whole = begun(&mut store, alice, there);
    received(&mut store, whole, &[Part::File, Part::Thumbnail]);
    let mut kept = transfers.start(of_bob, Part::File).unwrap();
    for (revision, action) in [
        ChannelAction::View,
        ChannelAction::Write,
        ChannelAction::SendFiles,
    ]
    .into_iter()
    .enumerate()
    {
        let revision = revision as u64 + 1;
        let (sending, half) = (
            begun(&mut store, alice, there),
            begun(&mut store, alice, there),
        );
        received(&mut store, half, &[Part::File]);
        let mut reception = transfers.start(sending, Part::File).unwrap();
        for harmless in [(action, &[EVERYONE][..]), (ChannelAction::React, &[])] {
            cuts.apply(&mut store, &table(revision, place, harmless))
                .unwrap();
            assert_eq!(pending(&store), [of_bob, photo, whole, sending, half]);
        }
        assert!(freed.try_recv().is_err(), "nothing to erase");

        cuts.apply(&mut store, &table(revision, place, (action, &[])))
            .unwrap();
        assert_eq!(pending(&store), [of_bob, photo, whole], "{action:?}");
        let late = store.record_part(half, Part::Thumbnail, (&empty(), 3), Signature::Other);
        assert!(!late.unwrap(), "nothing of a cut upload is kept");
        assert!(freed.try_recv().is_ok());
        // Ready at once, or never: nothing else would wake it.
        let cut = tokio::time::timeout(Duration::from_secs(5), reception.cancelled());
        assert!(cut.await.is_ok(), "{action:?}");
    }
    let still = tokio::time::timeout(Duration::from_millis(20), kept.cancelled()).await;
    assert!(still.is_err(), "that of bob goes on");
}

#[tokio::test]
async fn a_lost_right_cuts_uploads_in_memory() {
    a_lost_right_cuts_what_it_allowed(MemoryStore::default()).await;
}

#[tokio::test]
async fn a_lost_right_cuts_uploads_in_the_database() {
    a_lost_right_cuts_what_it_allowed(SqliteStore::open_in_memory().unwrap()).await;
}

/// A part accepted just before the cut is cut with it: nothing can come between
/// its check and its reception.
#[tokio::test]
async fn a_part_just_accepted_is_cut() {
    let mut store = MemoryStore::default();
    let ([alice, _], place) = people(&mut store);
    let transfers = Transfers::default();
    let (cuts, _freed) = UploadCuts::new(transfers.clone());
    let id = begun(&mut store, alice, Destination::Channel(place));
    let caller = (
        SessionKey {
            user: alice,
            serial: 1,
        },
        Timestamp(0),
    );
    let start = |store: &MemoryStore| start_part((store, &transfers), caller, (id, Part::File));
    let (size, mut reception) = start(&store).unwrap();
    assert_eq!(size, 3);
    assert!(matches!(start(&store), Err(PartRefusal::Conflict)));
    let closed = table(1, place, (ChannelAction::Write, &[]));
    cuts.apply(&mut store, &closed).unwrap();
    let cut = tokio::time::timeout(Duration::from_secs(5), reception.cancelled());
    assert!(cut.await.is_ok());
    assert!(matches!(start(&store), Err(PartRefusal::NotFound)));
}

/// A channel deleted takes its uploads with it: their reception ends too.
#[tokio::test]
async fn a_reception_ends_with_its_upload() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let ([alice, _], place) = people(&mut store);
    let transfers = Transfers::default();
    let (cuts, _freed) = UploadCuts::new(transfers.clone());
    let id = begun(&mut store, alice, Destination::Channel(place));
    let mut reception = transfers.start(id, Part::Thumbnail).unwrap();
    store.delete_channel(place).unwrap();
    assert_eq!(pending(&store), []);
    let open = table(1, place, (ChannelAction::View, &[EVERYONE]));
    cuts.apply(&mut store, &open).unwrap();
    let cut = tokio::time::timeout(Duration::from_secs(5), reception.cancelled());
    assert!(cut.await.is_ok());
}

/// F603: whoever no longer writes privately sends nothing to a conversation
/// either, which is no channel of the layout.
#[tokio::test]
async fn a_visitor_sends_nothing_more_to_a_conversation() {
    let mut store = MemoryStore::default();
    let ([alice, bob], _) = people(&mut store);
    let (cuts, mut freed) = UploadCuts::new(Transfers::default());
    let conversation = Destination::Channel(ChannelId::new(50).unwrap());
    let of_alice = begun(&mut store, alice, conversation);
    let of_bob = begun(&mut store, bob, conversation);
    let alice_is = |revision, rank| {
        let ranks = [(1, rank), (2, Rank::Admin)];
        table_of(revision, &ranks, open_layout(Vec::new()))
    };
    cuts.apply(&mut store, &alice_is(1, Rank::Member)).unwrap();
    assert_eq!(pending(&store), [of_alice, of_bob]);
    cuts.apply(&mut store, &alice_is(2, Rank::Visitor)).unwrap();
    assert_eq!(pending(&store), [of_bob]);
    assert!(freed.try_recv().is_ok());
}
