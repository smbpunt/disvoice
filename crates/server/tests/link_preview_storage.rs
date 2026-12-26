//! The storage of the previews (F389, F423): bounded pictures, a line of
//! their own in `storage`, the total quota respected, and nothing left when
//! the message goes, whatever takes it away. The removal of a preview by
//! its author or an admin comes with T148.

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;
mod retention_common;
mod storage_common;

use std::path::Path;
use std::time::Duration;

use common::fake_site::Route;
use direct_common::{create_group, direct_with, leave};
use disvoice_protocol::{
    CleanupAction, ClientMessage, Days, DeletionPolicy, MessageId, PreviewContent, Retention,
};
use files_common::{Session, get, stored_files};
use preview_common::{
    Previews, eventually, no_preview, page_with_image, picture, picture_ids, picture_preview_of,
    png, preview_of,
};
use retention_common::apply_keep;
use storage_common::{DAY, apply, fetch, set_retention};

const QUIET: Duration = Duration::from_millis(800);

fn site(previews: &Previews) {
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/article",
        Route::page("text/html", page_with_image("Article", "/image.png")),
    );
    site.route("/image.png", Route::page("image/png", png()));
    // Above both bounds of a displayed picture: 1,600 pixels a side, and 1 MiB
    // once reduced. No larger: without optimization, each million pixels takes
    // seconds on a loaded machine.
    let large = picture(1700, 700, image::ImageFormat::Jpeg);
    site.route("/photo", Route::page("image/jpeg", large));
}

/// Rows of `link_previews` in the database of a stopped server.
fn preview_rows(data: &Path) -> i64 {
    let path = data.join("disvoice.sqlite");
    let connection = rusqlite::Connection::open(path).unwrap();
    let count = "SELECT COUNT(*) FROM link_previews";
    connection.query_row(count, [], |row| row.get(0)).unwrap()
}

/// F388, F389, F423: a direct picture keeps a thumbnail of 256 KiB at most
/// and a picture of 1 MiB at most, counted on the line of the previews,
/// not in the member's use.
#[tokio::test]
async fn pictures_are_bounded_and_counted_on_their_line() {
    let previews = Previews::start("").await;
    site(&previews);
    let mut admin = previews.admin_session().await;
    let general = admin.channel("général");
    let sent = admin
        .send(general, Some("http://news.example/photo"), &[])
        .await
        .unwrap();
    let preview = picture_preview_of(&previews, &mut admin, sent.id).await;
    assert!(matches!(preview.content(), PreviewContent::Image { .. }));
    let server = previews.server.local_addr();
    let mut sizes = Vec::new();
    for id in picture_ids(&preview) {
        let path = format!("/previews/{id}");
        let served = get(server, Some(&admin.token), &path).await;
        assert_eq!(served.status, 200);
        sizes.push(served.body.len() as u64);
    }
    assert!(
        sizes[0] <= 256 * 1024 && sizes[1] <= 1024 * 1024,
        "{sizes:?}"
    );
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.link_previews_bytes, sizes.iter().sum::<u64>());
    previews.server.shutdown().await;
}

/// F389: the total quota reached, no preview picture is written: a card
/// comes without thumbnail, a direct picture has no preview.
#[tokio::test]
async fn the_total_quota_reached_no_picture_is_written() {
    let previews = Previews::start("[storage]\ntotal_quota_mb = 1").await;
    site(&previews);
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let server = previews.server.local_addr();
    let filler = vec![7u8; 1024 * 1024 - 64];
    let upload = alice.upload(server, general, "plein.bin", &filler).await;
    alice.send(general, None, &[upload]).await.unwrap();
    let card = alice
        .send(general, Some("http://news.example/article"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, card.id).await;
    let PreviewContent::Page { thumbnail, .. } = preview.content() else {
        panic!("a page");
    };
    assert_eq!(*thumbnail, None);
    alice
        .send(general, Some("http://news.example/photo"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(stored_files(previews.data.path()), 1);
    previews.server.shutdown().await;
}

/// Posts the link of the article and waits for its preview: its message.
async fn with_preview(session: &mut Session, channel: disvoice_protocol::ChannelId) -> MessageId {
    let sent = session
        .send(channel, Some("http://news.example/article"), &[])
        .await
        .unwrap();
    preview_of(session, sent.id).await;
    sent.id
}

/// F423: a preview leaves with its message, row and pictures: message
/// deleted (with an attachment), channel purged, retention, channel
/// deleted, group deleted.
#[tokio::test]
async fn previews_leave_with_their_messages() {
    let previews = Previews::start("").await;
    site(&previews);
    let data = previews.data.path().to_path_buf();
    let server = previews.server.local_addr();
    let mut admin = previews.admin_session().await;
    let mut bob = previews.member("bob").await;
    let mut carol = previews.member("carol").await;
    let general = admin.channel("général");
    let other = admin.channel("autre");
    let none_left = || stored_files(&data) == 0;
    // Deleted, with an attachment.
    let upload = admin.upload(server, general, "a.txt", b"contenu").await;
    let text = Some("http://news.example/article");
    let sent = admin.send(general, text, &[upload]).await.unwrap();
    preview_of(&mut admin, sent.id).await;
    let request = ClientMessage::DeleteMessage {
        message_id: sent.id,
    };
    admin.ask(request).await.0.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    // Purged; each new preview is a reuse with new identifiers.
    with_preview(&mut admin, general).await;
    let purge = CleanupAction::ChannelMessages {
        channel_id: general,
    };
    apply(&mut admin, purge).await.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    // Retention.
    with_preview(&mut admin, general).await;
    let keep = (Retention::Days7, Retention::Days7);
    set_retention(&mut admin, general, keep).await.unwrap();
    previews.clock.advance_seconds(8 * 24 * 60 * 60);
    eventually(Duration::from_secs(5), none_left).await;
    // Channel deleted.
    with_preview(&mut admin, other).await;
    let delete = ClientMessage::DeleteChannel { channel_id: other };
    admin.ask(delete).await.0.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    // Group deleted.
    let group = create_group(&mut admin, &[bob.user_id, carol.user_id], None)
        .await
        .unwrap();
    let group = group.parts().channel_id;
    with_preview(&mut admin, group).await;
    leave(&mut admin, group).await.unwrap();
    leave(&mut bob, group).await.unwrap();
    leave(&mut carol, group).await.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    previews.server.shutdown().await;
    assert_eq!(preview_rows(&data), 0);
}

/// F256, F423: cleaning the files of a channel, or the old files of the
/// server, takes the attachments and leaves the previews: their pictures
/// are still served and the history keeps them.
#[tokio::test]
async fn cleaning_files_leaves_the_previews() {
    let previews = Previews::start("").await;
    site(&previews);
    let data = previews.data.path().to_path_buf();
    let server = previews.server.local_addr();
    let mut admin = previews.admin_session().await;
    let general = admin.channel("général");
    let upload = admin.upload(server, general, "a.txt", b"contenu").await;
    let text = Some("http://news.example/article");
    let sent = admin.send(general, text, &[upload]).await.unwrap();
    let preview = preview_of(&mut admin, sent.id).await;
    let thumbnails = picture_ids(&preview);
    assert_eq!(thumbnails.len(), 1, "a card with its thumbnail");
    assert_eq!(stored_files(&data), 2);
    let path = format!("/previews/{}", thumbnails[0]);
    let files = CleanupAction::ChannelFiles {
        channel_id: general,
    };
    apply(&mut admin, files).await.unwrap();
    eventually(Duration::from_secs(5), || stored_files(&data) == 1).await;
    assert_eq!(get(server, Some(&admin.token), &path).await.status, 200);
    previews.clock.advance_seconds(2 * DAY);
    let old = CleanupAction::FilesOlderThan {
        days: Days::new(1).unwrap(),
    };
    apply(&mut admin, old).await.unwrap();
    assert_eq!(get(server, Some(&admin.token), &path).await.status, 200);
    assert_eq!(stored_files(&data), 1);
    let kept = storage_common::history(&mut admin, general).await;
    let message = kept.iter().find(|m| m.id == sent.id).unwrap();
    assert!(message.link_preview.is_some(), "the preview stays");
    previews.server.shutdown().await;
}

/// F368, F389, F423: a preview leaves with its direct message, purged or
/// under the retention of `[direct_messages]`, and with a message deleted
/// without attachment: no row, no file.
#[tokio::test]
async fn previews_leave_with_the_direct_messages() {
    let previews = Previews::start("").await;
    site(&previews);
    let data = previews.data.path().to_path_buf();
    let mut admin = previews.admin_session().await;
    let bob = previews.member("bob").await;
    let general = admin.channel("général");
    let none_left = || stored_files(&data) == 0;
    // Deleted, without attachment.
    let id = with_preview(&mut admin, general).await;
    let request = ClientMessage::DeleteMessage { message_id: id };
    admin.ask(request).await.0.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    // Purge of the direct messages.
    let place = direct_with(&mut admin, bob.user_id).await;
    with_preview(&mut admin, place).await;
    assert_eq!(stored_files(&data), 1);
    previews.clock.advance_seconds(8 * DAY);
    let week = Days::new(7).unwrap();
    let purge = CleanupAction::DirectMessagesOlderThan { days: week };
    apply(&mut admin, purge).await.unwrap();
    eventually(Duration::from_secs(5), none_left).await;
    // Retention of the direct messages.
    with_preview(&mut admin, place).await;
    assert_eq!(stored_files(&data), 1);
    let applied = apply_keep(&mut admin, "7", DeletionPolicy::Allow).await;
    assert!(applied.is_ok(), "{applied:?}");
    previews.clock.advance_seconds(8 * DAY);
    eventually(Duration::from_secs(5), none_left).await;
    previews.server.shutdown().await;
    assert_eq!(preview_rows(&data), 0);
}
