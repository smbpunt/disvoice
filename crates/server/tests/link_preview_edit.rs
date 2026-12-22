//! An edit and the preview of its message (F397, F33): the first link
//! unchanged, nothing moves and no site is contacted; changed, the old
//! preview goes for everyone with its pictures and the new link is loaded
//! like that of a new message (member rate, F420); gone, the preview goes.
//! A load still running for the old link is never written.

mod common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use disvoice_protocol::{LinkPreviewEvent, MessageId, ServerMessage};
use files_common::{Session, stored_files};
use preview_common::{
    Previews, SITE_ADDRESS, eventually, is_preview_of, no_preview, page, page_with_image, png,
    preview_of, received, remove,
};

const QUIET: Duration = Duration::from_millis(800);

fn is_removed(message: &ServerMessage, id: MessageId) -> bool {
    matches!(
        message,
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved { message_id, .. })
            if *message_id == id
    )
}

/// Pages `/a` (with a thumbnail) and `/b` on `news.example`.
fn site(previews: &Previews) {
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/a",
        Route::page("text/html", page_with_image("A", "/image.png")),
    );
    site.route("/b", Route::page("text/html", page("B", "")));
    site.route("/image.png", Route::page("image/png", png()));
}

fn connections(previews: &Previews) -> usize {
    previews.world.net.connections_to(SITE_ADDRESS)
}

async fn edit(session: &mut Session, id: MessageId, text: &str) {
    session.edit(id, Some(text), &[]).await.unwrap();
}

/// F397, R4: the same first link after an edit: the preview stays, a
/// removed one stays removed, a failed one is not tried again; no site is
/// contacted and nothing is announced.
#[tokio::test]
async fn the_same_first_link_moves_nothing() {
    let previews = Previews::start("").await;
    site(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let shown = alice
        .send(general, Some("voir http://news.example/a"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, shown.id).await;
    let hidden = alice
        .send(general, Some("http://news.example/b"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, hidden.id).await;
    remove(&mut alice, hidden.id).await.unwrap();
    let failed = alice
        .send(general, Some("http://news.example/missing"), &[])
        .await
        .unwrap();
    eventually(Duration::from_secs(5), || {
        previews.paths().iter().any(|path| path == "/missing")
    })
    .await;
    received(&mut bob, QUIET).await;
    let before = connections(&previews);
    edit(
        &mut alice,
        shown.id,
        "lire http://news.example/a puis `http://x.example`",
    )
    .await;
    edit(&mut alice, hidden.id, "encore http://news.example/b").await;
    edit(
        &mut alice,
        failed.id,
        "toujours http://news.example/missing",
    )
    .await;
    let to_bob = received(&mut bob, QUIET).await;
    let previews_seen = to_bob
        .iter()
        .filter(|m| matches!(m, ServerMessage::LinkPreview(_)));
    assert_eq!(previews_seen.count(), 0, "{to_bob:?}");
    let edited = to_bob
        .iter()
        .filter_map(|m| match m {
            ServerMessage::MessageEdited { message } => Some(message),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(edited.len(), 3);
    assert!(edited[0].link_preview.is_some(), "the preview stays");
    assert_eq!(edited[1].link_preview, None, "removed stays removed");
    assert_eq!(edited[2].link_preview, None);
    assert_eq!(connections(&previews), before, "no connection");
    previews.server.shutdown().await;
}

/// F397: another first link: the old preview goes for its readers, with
/// its pictures, and the new link is loaded; no link any more: the preview
/// goes. A removed preview goes too when its link changes.
#[tokio::test]
async fn another_first_link_replaces_the_preview() {
    let previews = Previews::start("").await;
    site(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/a"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, sent.id).await;
    assert!(stored_files(previews.data.path()) > 0);
    edit(&mut alice, sent.id, "plutôt http://news.example/b").await;
    let wait = bob.wait_for(|m| is_removed(m, sent.id));
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .unwrap();
    let replaced = preview_of(&mut bob, sent.id).await;
    assert_eq!(replaced.url().as_str(), "http://news.example/b");
    assert_eq!(stored_files(previews.data.path()), 0, "pictures erased");
    edit(&mut alice, sent.id, "plus de lien").await;
    let wait = bob.wait_for(|m| is_removed(m, sent.id));
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .unwrap();
    no_preview(&mut bob, QUIET).await;
    remove(&mut alice, sent.id).await.unwrap();
    edit(&mut alice, sent.id, "de nouveau http://news.example/a").await;
    let back = preview_of(&mut bob, sent.id).await;
    assert_eq!(back.url().as_str(), "http://news.example/a");
    previews.server.shutdown().await;
}

/// F397, F420: a new link brought by an edit counts in the rate of its
/// author like a new message: the sixth load of the minute is not done.
#[tokio::test]
async fn a_new_link_by_edit_counts_in_the_member_rate() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    for n in 0..6 {
        let path = format!("/p{n}");
        let route = Route::page("text/html", page(&format!("Page {n}"), ""));
        previews.world.site.route(&path, route);
    }
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/p0"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, sent.id).await;
    for n in 1..5 {
        edit(&mut alice, sent.id, &format!("http://news.example/p{n}")).await;
        let shown = preview_of(&mut alice, sent.id).await;
        assert_eq!(shown.url().as_str(), format!("http://news.example/p{n}"));
    }
    assert_eq!(previews.requests(), 5);
    edit(&mut alice, sent.id, "http://news.example/p5").await;
    let later = received(&mut alice, QUIET).await;
    assert!(
        !later.iter().any(|m| is_preview_of(m, sent.id)),
        "{later:?}"
    );
    assert_eq!(previews.requests(), 5, "the sixth is not loaded");
    previews.server.shutdown().await;
}

/// F397: a load still running for the old first link is not written once
/// the link changed; the new one is.
#[tokio::test]
async fn a_load_for_the_old_link_is_not_written() {
    let previews = Previews::start("").await;
    site(&previews);
    let slow = Route::Delayed(
        Duration::from_millis(600),
        Box::new(Route::page("text/html", page("Lente", ""))),
    );
    previews.world.site.route("/slow", slow);
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/slow"), &[])
        .await
        .unwrap();
    eventually(Duration::from_secs(5), || previews.requests() == 1).await;
    edit(&mut alice, sent.id, "http://news.example/b").await;
    let shown = preview_of(&mut alice, sent.id).await;
    assert_eq!(shown.url().as_str(), "http://news.example/b");
    let later = received(&mut alice, Duration::from_millis(1200)).await;
    let previews_seen = later
        .iter()
        .filter(|m| matches!(m, ServerMessage::LinkPreview(_)));
    assert_eq!(previews_seen.count(), 0, "{later:?}");
    previews.server.shutdown().await;
}

/// F397, F399: previews disabled, an edit that changes the first link
/// announces nothing; enabled again, the message has the preview of its new
/// link once loaded, never the old one.
#[tokio::test]
async fn an_edit_while_disabled_announces_nothing() {
    let previews = Previews::start("").await;
    site(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/a"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, sent.id).await;
    previews
        .set(disvoice_protocol::FeatureState::Disabled, &[], &[])
        .await;
    let asked = previews.requests();
    edit(&mut alice, sent.id, "http://news.example/b").await;
    let to_bob = received(&mut bob, QUIET).await;
    assert!(
        !to_bob
            .iter()
            .any(|m| matches!(m, ServerMessage::LinkPreview(_))),
        "{to_bob:?}"
    );
    assert_eq!(previews.requests(), asked, "nothing loaded");
    previews
        .set(disvoice_protocol::FeatureState::Enabled, &[], &[])
        .await;
    edit(&mut alice, sent.id, "toujours http://news.example/b").await;
    let after = received(&mut bob, QUIET).await;
    let edited = after.iter().find_map(|m| match m {
        ServerMessage::MessageEdited { message } => Some(message),
        _ => None,
    });
    assert_eq!(
        edited.unwrap().link_preview,
        None,
        "the old preview is gone"
    );
    previews.server.shutdown().await;
}
