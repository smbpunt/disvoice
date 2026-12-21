//! F240, F243: a cancelled transfer frees its place in the line at once:
//! with 4 thumbnails under way and a download waiting, leaving the thread
//! cancels the thumbnails and the download starts.

use std::sync::Arc;
use std::time::Duration;

use image::{Rgb, RgbImage};

use super::transfers::{attach, chat, open_accueil, write};
use super::{Client, server};
use crate::app::intent::{FilesIntent, Intent, PictureIntent};
use crate::app::view::AppView;
use crate::files::picture::tests::jpeg;
use crate::files::transfer::fake::FakeTransport;

/// Images and cards of the thread.
fn files(
    view: &AppView,
) -> (
    Vec<disvoice_protocol::FileId>,
    Vec<disvoice_protocol::FileId>,
) {
    let messages = chat(view)
        .map(|chat| chat.messages.clone())
        .unwrap_or_default();
    let pictures = messages
        .iter()
        .flat_map(|message| {
            message
                .attachments
                .pictures
                .iter()
                .filter_map(|shown| shown.picture.file())
        })
        .collect();
    let cards = messages
        .iter()
        .flat_map(|message| message.attachments.cards.iter().map(|card| card.file))
        .collect();
    (pictures, cards)
}

/// Waits until the fake transport saw `count` requests, at most 5 s.
async fn attempts(fake: &FakeTransport, count: usize) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if fake.attempts() >= count {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cancel_lets_the_next_transfer_start() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    // Alice's thumbnails never end; her four places are taken.
    let fake = FakeTransport::held();
    fake.hold_thumbnails();
    let mut alice = Client::launch_transport(Arc::new(fake.clone())).await;
    alice.add_server(&server, "alice").await;
    open_accueil(&mut alice).await;
    // Bob posts four photos and a file, through the real transport.
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    open_accueil(&mut bob).await;
    let photo = jpeg(&RgbImage::from_pixel(64, 48, Rgb([20, 90, 160])));
    let mut paths: Vec<_> = (0..4)
        .map(|index| write(bob.dir.path(), &format!("photo{index}.jpg"), &photo))
        .collect();
    paths.push(write(bob.dir.path(), "notes.txt", b"hello"));
    attach(&mut bob, paths).await;
    bob.send(Intent::SendDraft);
    let view = alice
        .wait("files shown", |view| files(view).1.len() == 1)
        .await;
    let (pictures, cards) = files(&view);
    alice.send(Intent::Files(FilesIntent::Pictures(PictureIntent::Near(
        pictures.into_iter().map(Into::into).collect(),
    ))));
    assert!(attempts(&fake, 4).await, "four thumbnails under way");
    alice.send(Intent::Files(FilesIntent::Download(cards[0])));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.attempts(), 4, "the download waits in line");
    // Leaving the thread cancels the thumbnails: the download starts.
    alice.send(Intent::OpenHome);
    assert!(attempts(&fake, 5).await, "the download started");
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
