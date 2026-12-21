//! The storage of the previews (F389, F423): bounded pictures, a line of
//! their own in `storage`, the total quota respected, and nothing left when
//! the message goes, whatever takes it away. The removal of a preview by
//! its author or an admin comes with T148.

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;
mod storage_common;

use std::path::Path;
use std::time::Duration;

use common::fake_site::Route;
use direct_common::{create_group, leave};
use disvoice_protocol::{CleanupAction, ClientMessage, MessageId, PreviewContent, Retention};
use files_common::{Session, get, stored_files};
use preview_common::{
    Previews, eventually, no_preview, page_with_image, picture, picture_ids, png, preview_of,
};
use storage_common::{apply, fetch, set_retention};

const QUIET: Duration = Duration::from_millis(800);

fn site(previews: &Previews) {
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/article",
        Route::page("text/html", page_with_image("Article", "/image.png")),
    );
    site.route("/image.png", Route::page("image/png", png()));
    let large = picture(3000, 2000, image::ImageFormat::Jpeg);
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
    let preview = preview_of(&mut admin, sent.id).await;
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
