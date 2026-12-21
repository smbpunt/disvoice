//! Who reads a preview (F428): its event goes to the readers of the
//! message only, and `GET /previews/…` serves its pictures to them only,
//! the right read again at each request; `404` otherwise, whatever the
//! reason. A preview obtained after the previews were disabled is not
//! written. The removal (author, admin) comes with T148.

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use direct_common::direct_with;
use disvoice_protocol::{ClientMessage, FeatureState, HistoryAnchor, ServerMessage};
use files_common::{Session, get};
use preview_common::{
    Previews, eventually, no_preview, page_with_image, picture_ids, png, preview_of,
};

const QUIET: Duration = Duration::from_millis(800);

fn with_picture(previews: &Previews) {
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/article",
        Route::page("text/html", page_with_image("Article", "/image.png")),
    );
    site.route("/image.png", Route::page("image/png", png()));
}

async fn status(previews: &Previews, session: Option<&Session>, id: &str) -> u16 {
    let token = session.map(|session| &session.token);
    let path = format!("/previews/{id}");
    get(previews.server.local_addr(), token, &path).await.status
}

/// A reader downloads the thumbnail; no token, a member arrived after the
/// message (history "since arrival"), a message deleted and previews
/// disabled all give `404`.
#[tokio::test]
async fn pictures_are_served_to_readers_only() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/article"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut bob, sent.id).await;
    let id = picture_ids(&preview).remove(0);
    let server = previews.server.local_addr();
    let served = get(server, Some(&bob.token), &format!("/previews/{id}")).await;
    assert_eq!(served.status, 200);
    assert!(!served.body.is_empty());
    assert_eq!(status(&previews, None, &id).await, 404);
    assert_eq!(
        status(&previews, Some(&bob), "0123456789abcdef0123456789abcdef").await,
        404
    );
    let late = previews.member("late").await;
    assert_eq!(status(&previews, Some(&late), &id).await, 404);
    previews
        .server
        .set_link_previews(FeatureState::Disabled)
        .await;
    assert_eq!(status(&previews, Some(&bob), &id).await, 404);
    previews
        .server
        .set_link_previews(FeatureState::Enabled)
        .await;
    assert_eq!(status(&previews, Some(&bob), &id).await, 200);
    let request = ClientMessage::DeleteMessage {
        message_id: sent.id,
    };
    alice.ask(request).await.0.unwrap();
    assert_eq!(status(&previews, Some(&bob), &id).await, 404);
    previews.server.shutdown().await;
}

/// The event of a preview goes to its readers only: a channel reserved to
/// the admins, a conversation and its non-participant.
#[tokio::test]
async fn the_preview_goes_to_readers_only() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut admin = previews.admin_session().await;
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let reserved = admin.channel("réservé");
    let link = Some("http://news.example/article");
    let secret = admin.send(reserved, link, &[]).await.unwrap();
    let preview = preview_of(&mut admin, secret.id).await;
    no_preview(&mut alice, QUIET).await;
    let id = picture_ids(&preview).remove(0);
    assert_eq!(status(&previews, Some(&alice), &id).await, 404);
    let conversation = direct_with(&mut alice, bob.user_id).await;
    let private = alice.send(conversation, link, &[]).await.unwrap();
    let shown = preview_of(&mut bob, private.id).await;
    preview_of(&mut alice, private.id).await;
    no_preview(&mut admin, QUIET).await;
    let id = picture_ids(&shown).remove(0);
    assert_eq!(status(&previews, Some(&bob), &id).await, 200);
    assert_eq!(status(&previews, Some(&admin), &id).await, 404);
    previews.server.shutdown().await;
}

/// A preview obtained after the previews were disabled is not written: no
/// event, and nothing in the history once they are enabled again.
#[tokio::test]
async fn a_preview_obtained_after_disabling_is_not_written() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    let body = page_with_image("Lente", "/image.png");
    let slow = Route::Delayed(
        Duration::from_millis(600),
        Box::new(Route::page("text/html", body)),
    );
    previews.world.site.route("/slow", slow);
    previews
        .world
        .site
        .route("/image.png", Route::page("image/png", png()));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/slow"), &[])
        .await
        .unwrap();
    eventually(Duration::from_secs(5), || previews.requests() == 1).await;
    previews
        .server
        .set_link_previews(FeatureState::Disabled)
        .await;
    no_preview(&mut alice, Duration::from_millis(1500)).await;
    previews
        .server
        .set_link_previews(FeatureState::Enabled)
        .await;
    let request = ClientMessage::FetchHistory {
        channel_id: general,
        anchor: HistoryAnchor::Latest,
    };
    alice.ask(request).await.0.unwrap();
    let ServerMessage::History { messages, .. } = alice
        .wait_for(|m| matches!(m, ServerMessage::History { .. }))
        .await
    else {
        unreachable!()
    };
    let found = messages.iter().find(|m| m.id == sent.id).unwrap();
    assert_eq!(found.link_preview, None);
    previews.server.shutdown().await;
}
