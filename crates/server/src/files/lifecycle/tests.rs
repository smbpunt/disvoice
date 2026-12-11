//! Life of the contents against a real database and the contents in
//! memory: the code goes through `BlobStore` only.

use std::sync::Arc;

use disvoice_protocol::{
    ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, FileName, FilePolicy, FileSize,
    HistoryMode, Nickname, Position, PublicKey, Timestamp, UploadContent, UploadId, UploadSpec,
};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::*;
use crate::auth::login::UserWriter;
use crate::files::memory::MemoryBlobs;
use crate::files::store::{UploadDraft, UploadReader};
use crate::layout::{ChannelDraft, ChannelWriter};

fn hash_of(bytes: &[u8]) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    BlobHash::finish(hasher)
}

/// A database in `dir` holding one pending upload of 3 bytes.
async fn database_with_upload(dir: &std::path::Path) -> (Database, UploadId) {
    let database = Database::open(&dir.join("test.db")).unwrap();
    let id = database
        .call(|store| {
            let nickname = Nickname::new("alice").unwrap();
            let key = PublicKey::from_bytes([1; 32]);
            let user = store.create_user(&key, &nickname, Timestamp(0)).unwrap();
            let channel = store
                .insert_channel(&ChannelDraft {
                    category_id: None,
                    name: ChannelName::new("salon").unwrap(),
                    kind: ChannelKind::Text,
                    position: Position(0),
                    history: HistoryMode::Full,
                    audience: ChannelAudience::Everyone,
                    formatting: ChannelFormatting::Enabled,
                    files: FilePolicy::Everyone,
                    keep_files: disvoice_protocol::Retention::default(),
                    keep_messages: disvoice_protocol::Retention::default(),
                })
                .unwrap();
            let draft = UploadDraft {
                owner: SessionKey {
                    user: user.id,
                    serial: 1,
                },
                destination: crate::files::Destination::Channel(channel),
                spec: UploadSpec {
                    name: FileName::new("a.txt").unwrap(),
                    size: FileSize::new(3).unwrap(),
                    content: UploadContent::File,
                },
                expires_at: Timestamp(1_000),
            };
            store.insert_upload(&draft).unwrap()
        })
        .await
        .unwrap();
    (database, id)
}

async fn written(blobs: &MemoryBlobs, bytes: &[u8]) -> <MemoryBlobs as BlobStore>::Writer {
    let mut writer = blobs.create().await.unwrap();
    writer.write(bytes).await.unwrap();
    writer
}

#[test]
fn reconcile_sorts_orphans_and_missing_contents() {
    let (a, b, c) = (hash_of(b"a"), hash_of(b"b"), hash_of(b"c"));
    let (orphans, missing) = reconcile(vec![a.clone(), b.clone()], vec![b, c.clone()]);
    assert_eq!(orphans, [a]);
    assert_eq!(missing, [c]);
}

#[tokio::test]
async fn erase_removes_each_content() {
    let blobs = MemoryBlobs::default();
    let (a, b) = (hash_of(b"a"), hash_of(b"b"));
    for (hash, bytes) in [(&a, b"a"), (&b, b"b")] {
        written(&blobs, bytes).await.commit(hash).await.unwrap();
    }
    assert_eq!(erase(&blobs, std::slice::from_ref(&a)).await, 1);
    assert_eq!(blobs.contents().keys().collect::<Vec<_>>(), [&b]);
}

/// A received part is put in place and recorded; one whose upload
/// disappeared meanwhile is erased again at once.
#[tokio::test]
async fn a_settled_part_is_recorded_or_erased() {
    let dir = tempfile::tempdir().unwrap();
    let (database, id) = database_with_upload(dir.path()).await;
    let (blobs, gate) = (MemoryBlobs::default(), Arc::new(Mutex::new(())));
    let hash = hash_of(b"abc");
    let received = |writer, id| Received {
        part: (id, Part::File),
        writer,
        hash: hash.clone(),
        size: 3,
        signature: Signature::Other,
    };
    let writer = written(&blobs, b"abc").await;
    settle_detached(
        database.clone(),
        blobs.clone(),
        Arc::clone(&gate),
        received(writer, id),
    )
    .await
    .unwrap();
    let upload = database.call(move |store| store.upload(id)).await.unwrap();
    assert_eq!(upload.unwrap().unwrap().file, Some(hash.clone()));
    assert!(blobs.contents().contains_key(&hash));
    // Same content for an upload that no longer exists: it stays, still
    // referenced by the first upload.
    let gone = UploadId::new(99).unwrap();
    let writer = written(&blobs, b"abc").await;
    settle_detached(
        database.clone(),
        blobs.clone(),
        Arc::clone(&gate),
        received(writer, gone),
    )
    .await
    .unwrap();
    assert!(blobs.contents().contains_key(&hash));
    // Once the upload is removed, nothing references it any more.
    let all = database.call(|store| store.remove_uploads(UploadFilter::All));
    all.await.unwrap().unwrap();
    let writer = written(&blobs, b"xyz").await;
    let other = Received {
        hash: hash_of(b"xyz"),
        ..received(writer, gone)
    };
    settle_detached(database, blobs.clone(), gate, other)
        .await
        .unwrap();
    assert!(blobs.contents().is_empty());
}

/// The request that receives a part may be dropped at any await (client
/// gone): the content put in place is still recorded.
#[tokio::test]
async fn a_dropped_request_still_records_its_part() {
    let dir = tempfile::tempdir().unwrap();
    let (database, id) = database_with_upload(dir.path()).await;
    let (blobs, gate) = (MemoryBlobs::default(), Arc::new(Mutex::new(())));
    let hash = hash_of(b"abc");
    let held = gate.lock().await;
    let writer = written(&blobs, b"abc").await;
    let received = Received {
        part: (id, Part::File),
        writer,
        hash: hash.clone(),
        size: 3,
        signature: Signature::Other,
    };
    let request = tokio::spawn(settle_detached(
        database.clone(),
        blobs.clone(),
        Arc::clone(&gate),
        received,
    ));
    tokio::task::yield_now().await;
    request.abort();
    drop(held);
    let mut recorded = None;
    for _ in 0..100 {
        let upload = database.call(move |store| store.upload(id)).await.unwrap();
        recorded = upload.unwrap().unwrap().file;
        if recorded.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(recorded, Some(hash.clone()));
    assert!(blobs.contents().contains_key(&hash));
}

/// At startup, a content that the database does not know is erased.
#[tokio::test]
async fn start_erases_the_orphans() {
    let dir = tempfile::tempdir().unwrap();
    let (database, _) = database_with_upload(dir.path()).await;
    let blobs = MemoryBlobs::default();
    written(&blobs, b"orphan")
        .await
        .commit(&hash_of(b"orphan"))
        .await
        .unwrap();
    start(&database, &blobs).await.unwrap();
    assert!(blobs.contents().is_empty());
}
