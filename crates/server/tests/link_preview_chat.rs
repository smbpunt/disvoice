//! Link previews in the chat (F381, F382, F391, F392): the message goes out
//! first, its preview follows to those who read it, then travels with it;
//! a link loaded less than 24 hours before is reused.

mod common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use disvoice_protocol::{ClientMessage, History, HistoryAnchor, PreviewContent, ServerMessage};
use preview_common::{Previews, no_preview, page, page_with_image, png, preview_of};

/// F391: the message comes at once, without preview; the preview follows,
/// to the author and to another reader; it then comes with the message in
/// the history.
#[tokio::test]
async fn the_message_comes_first_then_its_preview_travels_with_it() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/article",
        Route::page("text/html", page_with_image("Un article", "/image.png")),
    );
    site.route("/image.png", Route::page("image/png", png()));
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("lire http://news.example/article"), &[])
        .await
        .unwrap();
    assert_eq!(sent.link_preview, None);
    let shown = preview_of(&mut alice, sent.id).await;
    assert_eq!(preview_of(&mut bob, sent.id).await, shown);
    let PreviewContent::Page {
        title, thumbnail, ..
    } = shown.content()
    else {
        panic!("a page: {shown:?}");
    };
    assert_eq!(title.as_str(), "Un article");
    assert!(thumbnail.is_some());
    assert_eq!(shown.url().as_str(), "http://news.example/article");
    let request = ClientMessage::FetchHistory {
        channel_id: general,
        anchor: HistoryAnchor::Latest,
    };
    bob.ask(request).await.0.unwrap();
    let history = bob
        .wait_for(|message| matches!(message, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = history else {
        unreachable!()
    };
    let found = messages
        .iter()
        .find(|message| message.id == sent.id)
        .unwrap();
    assert_eq!(found.link_preview.as_ref(), Some(&shown));
    previews.server.shutdown().await;
}

/// F392: a second message with the same link has the same preview without a
/// new load; after 24 hours, the next one loads again.
#[tokio::test]
async fn a_link_loaded_within_a_day_is_reused() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    previews
        .world
        .site
        .route("/article", Route::page("text/html", page("Un article", "")));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let text = Some("http://news.example/article");
    let first = alice.send(general, text, &[]).await.unwrap();
    let loaded = preview_of(&mut alice, first.id).await;
    assert_eq!(previews.requests(), 1);
    previews.clock.advance_seconds(24 * 60 * 60 - 1);
    let second = alice.send(general, text, &[]).await.unwrap();
    let reused = preview_of(&mut alice, second.id).await;
    assert_eq!(reused.content(), loaded.content());
    assert_eq!(previews.requests(), 1, "no new load");
    previews.clock.advance_seconds(1);
    let third = alice.send(general, text, &[]).await.unwrap();
    preview_of(&mut alice, third.id).await;
    assert_eq!(previews.requests(), 2, "loaded again after 24 hours");
    previews.server.shutdown().await;
}

/// F382: a link in code gives no preview; the first link outside code does.
#[tokio::test]
async fn the_preview_is_that_of_the_first_link_outside_code() {
    let previews = Previews::start("").await;
    previews.site("news.example").site("code.example");
    let site = &previews.world.site;
    site.route("/article", Route::page("text/html", page("Article", "")));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let in_code = alice
        .send(general, Some("`http://code.example/x`"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, Duration::from_millis(500)).await;
    let text = "`http://code.example/x` puis http://news.example/article";
    let sent = alice.send(general, Some(text), &[]).await.unwrap();
    let preview = preview_of(&mut alice, sent.id).await;
    assert_eq!(preview.url().as_str(), "http://news.example/article");
    assert!(!previews.paths().iter().any(|path| path == "/x"));
    assert_ne!(in_code.id, sent.id);
    previews.server.shutdown().await;
}
