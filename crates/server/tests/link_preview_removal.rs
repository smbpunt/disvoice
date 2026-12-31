//! Removal of a preview (F394, F395, F423, F428): by its author, or by an
//! admin in a channel: in a conversation, everyone removes their own only.
//! The texts and pictures go, files included; the readers hear it, the
//! author too when an admin removed it; the message does not change. A
//! message one cannot read answers as an unknown one.

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use direct_common::direct_with;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, FeatureState, History, HistoryAnchor, LinkPreviewEvent,
    MessageId, ServerMessage,
};
use files_common::{Session, get, stored_files};
use preview_common::{Previews, page_with_image, picture_ids, png, preview_of, received, remove};

const QUIET: Duration = Duration::from_millis(800);
const LINK: &str = "http://news.example/article";

/// A site whose article has a thumbnail.
fn with_picture(previews: &Previews) {
    previews.site("news.example");
    let site = &previews.world.site;
    site.route(
        "/article",
        Route::page("text/html", page_with_image("Article", "/image.png")),
    );
    site.route(
        "/other",
        Route::page("text/html", page_with_image("Autre", "/image.png")),
    );
    site.route("/image.png", Route::page("image/png", png()));
}

fn is_removed(message: &ServerMessage, id: MessageId) -> bool {
    matches!(
        message,
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved { message_id, .. })
            if *message_id == id
    )
}

fn is_moderated(message: &ServerMessage, id: MessageId) -> bool {
    matches!(
        message,
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewModerated { message_id, .. })
            if *message_id == id
    )
}

/// Waits for `link_preview_removed` of message `id`.
async fn removed(session: &mut Session, id: MessageId) {
    let wait = session.wait_for(|m| is_removed(m, id));
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("link_preview_removed");
}

/// The message `id` as the history of `channel` gives it to `session`.
async fn in_history(
    session: &mut Session,
    channel: ChannelId,
    id: MessageId,
) -> disvoice_protocol::ChatMessage {
    let request = ClientMessage::FetchHistory {
        channel_id: channel,
        anchor: HistoryAnchor::Latest,
    };
    session.ask(request).await.0.unwrap();
    let ServerMessage::History(History { messages, .. }) = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await
    else {
        unreachable!()
    };
    messages.into_iter().find(|m| m.id == id).unwrap()
}

async fn picture_status(previews: &Previews, session: &Session, id: &str) -> u16 {
    let path = format!("/previews/{id}");
    let address = previews.server.local_addr();
    get(address, Some(&session.token), &path).await.status
}

/// F394, F423, F428: the author removes the preview of their message: the
/// readers hear it, nobody is told it was moderated, the message is not
/// edited, no picture is left on the disk and its address answers `404`.
#[tokio::test]
async fn the_author_removes_the_preview_and_no_file_is_left() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice.send(general, Some(LINK), &[]).await.unwrap();
    let preview = preview_of(&mut bob, sent.id).await;
    preview_of(&mut alice, sent.id).await;
    let picture = picture_ids(&preview).remove(0);
    assert_eq!(picture_status(&previews, &bob, &picture).await, 200);
    assert!(stored_files(previews.data.path()) > 0);
    let request = disvoice_protocol::LinkPreviewRequest::RemoveLinkPreview {
        message_id: sent.id,
    };
    let (answer, mut messages) = alice.ask(ClientMessage::LinkPreview(request)).await;
    answer.unwrap();
    removed(&mut bob, sent.id).await;
    assert_eq!(stored_files(previews.data.path()), 0);
    assert_eq!(picture_status(&previews, &bob, &picture).await, 404);
    messages.extend(received(&mut alice, QUIET).await);
    assert!(messages.iter().any(|m| is_removed(m, sent.id)));
    assert!(!messages.iter().any(|m| is_moderated(m, sent.id)));
    let edits = messages
        .iter()
        .filter(|m| matches!(m, ServerMessage::MessageEdited { .. }));
    assert_eq!(edits.count(), 0);
    let kept = in_history(&mut bob, general, sent.id).await;
    assert_eq!(kept.link_preview, None);
    assert_eq!(kept.edited_at, None);
    assert_eq!(kept.content, sent.content);
    previews.server.shutdown().await;
}

/// F395, F428: a member does not remove the preview of another, in a
/// channel as in a conversation (`forbidden`), and nothing moves.
#[tokio::test]
async fn a_member_does_not_remove_the_preview_of_another() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let in_channel = alice.send(general, Some(LINK), &[]).await.unwrap();
    preview_of(&mut bob, in_channel.id).await;
    let conversation = direct_with(&mut alice, bob.user_id).await;
    let private = alice.send(conversation, Some(LINK), &[]).await.unwrap();
    preview_of(&mut bob, private.id).await;
    for id in [in_channel.id, private.id] {
        assert_eq!(remove(&mut bob, id).await, Err(ErrorCode::Forbidden));
    }
    let messages = received(&mut alice, QUIET).await;
    for id in [in_channel.id, private.id] {
        let told = |m: &ServerMessage| is_removed(m, id) || is_moderated(m, id);
        assert!(!messages.iter().any(told), "{messages:?}");
    }
    let kept = in_history(&mut bob, general, in_channel.id).await;
    assert!(kept.link_preview.is_some());
    previews.server.shutdown().await;
}

/// F395, F428: an admin removes the preview of a member in a channel: the
/// readers hear it, the author alone is told it was moderated.
#[tokio::test]
async fn an_admin_removes_the_preview_of_a_member() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut admin = previews.admin_session().await;
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let sent = alice.send(general, Some(LINK), &[]).await.unwrap();
    preview_of(&mut admin, sent.id).await;
    preview_of(&mut bob, sent.id).await;
    remove(&mut admin, sent.id).await.unwrap();
    let to_alice = received(&mut alice, QUIET).await;
    assert!(to_alice.iter().any(|m| is_removed(m, sent.id)));
    let moderated = to_alice.iter().filter(|m| is_moderated(m, sent.id));
    assert_eq!(moderated.count(), 1);
    let to_bob = received(&mut bob, QUIET).await;
    assert!(to_bob.iter().any(|m| is_removed(m, sent.id)));
    assert!(!to_bob.iter().any(|m| is_moderated(m, sent.id)));
    let to_admin = received(&mut admin, QUIET).await;
    assert!(!to_admin.iter().any(|m| is_moderated(m, sent.id)));
    assert_eq!(stored_files(previews.data.path()), 0);
    previews.server.shutdown().await;
}

/// F394: an admin who removes the preview of his own message is its
/// author: he does not receive `link_preview_moderated`, nobody does.
#[tokio::test]
async fn an_admin_removing_his_own_preview_is_not_told_moderated() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut admin = previews.admin_session().await;
    let mut bob = previews.member("bob").await;
    let general = admin.channel("général");
    let sent = admin.send(general, Some(LINK), &[]).await.unwrap();
    preview_of(&mut admin, sent.id).await;
    preview_of(&mut bob, sent.id).await;
    let request = disvoice_protocol::LinkPreviewRequest::RemoveLinkPreview {
        message_id: sent.id,
    };
    let (answer, mut to_admin) = admin.ask(ClientMessage::LinkPreview(request)).await;
    answer.unwrap();
    to_admin.extend(received(&mut admin, QUIET).await);
    assert!(to_admin.iter().any(|m| is_removed(m, sent.id)));
    assert!(
        !to_admin.iter().any(|m| is_moderated(m, sent.id)),
        "{to_admin:?}"
    );
    let to_bob = received(&mut bob, QUIET).await;
    assert!(to_bob.iter().any(|m| is_removed(m, sent.id)));
    assert!(!to_bob.iter().any(|m| is_moderated(m, sent.id)));
    previews.server.shutdown().await;
}

/// F395, F330, F428, X208: an admin removes the preview of nobody else in a
/// conversation. Outside it, his request answers as for an unknown message; in
/// it, it is refused, and only his own preview goes.
#[tokio::test]
async fn in_a_conversation_an_admin_removes_only_their_own() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut admin = previews.admin_session().await;
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let private = direct_with(&mut alice, bob.user_id).await;
    let secret = alice.send(private, Some(LINK), &[]).await.unwrap();
    preview_of(&mut bob, secret.id).await;
    let unknown = MessageId::new(secret.id.get() + 1_000).unwrap();
    assert_eq!(remove(&mut admin, unknown).await, Err(ErrorCode::NotFound));
    assert_eq!(
        remove(&mut admin, secret.id).await,
        Err(ErrorCode::NotFound)
    );
    let to_bob = received(&mut bob, QUIET).await;
    assert!(!to_bob.iter().any(|m| is_removed(m, secret.id)));
    let with_admin = direct_with(&mut alice, admin.user_id).await;
    let shared = alice.send(with_admin, Some(LINK), &[]).await.unwrap();
    preview_of(&mut admin, shared.id).await;
    let refused = remove(&mut admin, shared.id).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let to_alice = received(&mut alice, QUIET).await;
    assert!(!to_alice.iter().any(|m| is_removed(m, shared.id)));
    assert!(!to_alice.iter().any(|m| is_moderated(m, shared.id)));
    let own = admin.send(with_admin, Some(LINK), &[]).await.unwrap();
    preview_of(&mut alice, own.id).await;
    remove(&mut admin, own.id).await.unwrap();
    previews.server.shutdown().await;
}

/// F424: a removal while the load runs answers like any removal without
/// preview and changes nothing: the preview comes once loaded.
#[tokio::test]
async fn removing_during_the_load_tells_nothing() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let slow = Route::Delayed(
        Duration::from_millis(600),
        Box::new(Route::page(
            "text/html",
            page_with_image("Lente", "/image.png"),
        )),
    );
    previews.world.site.route("/slow", slow);
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/slow"), &[])
        .await
        .unwrap();
    preview_common::eventually(Duration::from_secs(5), || previews.requests() == 1).await;
    let request = disvoice_protocol::LinkPreviewRequest::RemoveLinkPreview {
        message_id: sent.id,
    };
    let (answer, before) = alice.ask(ClientMessage::LinkPreview(request)).await;
    assert_eq!(answer, Ok(()));
    assert!(
        !before
            .iter()
            .any(|m| matches!(m, ServerMessage::LinkPreview(_)))
    );
    preview_of(&mut alice, sent.id).await;
    previews.server.shutdown().await;
}

/// F424: no preview to remove (none, already removed, previews disabled)
/// is accepted without effect and tells nothing; disabled, nothing is
/// erased: the preview comes back with the previews.
#[tokio::test]
async fn removing_nothing_is_accepted_without_effect() {
    let previews = Previews::start("").await;
    with_picture(&previews);
    let mut alice = previews.member("alice").await;
    let mut bob = previews.member("bob").await;
    let general = alice.channel("général");
    let plain = alice.send(general, Some("bonjour"), &[]).await.unwrap();
    let kept = alice.send(general, Some(LINK), &[]).await.unwrap();
    preview_of(&mut bob, kept.id).await;
    let gone = alice
        .send(general, Some("http://news.example/other"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, gone.id).await;
    remove(&mut alice, gone.id).await.unwrap();
    removed(&mut bob, gone.id).await;
    remove(&mut alice, gone.id).await.unwrap();
    remove(&mut alice, plain.id).await.unwrap();
    previews.set(FeatureState::Disabled, &[], &[]).await;
    remove(&mut alice, kept.id).await.unwrap();
    let to_bob = received(&mut bob, QUIET).await;
    let previews_seen = to_bob
        .iter()
        .filter(|m| matches!(m, ServerMessage::LinkPreview(_)));
    assert_eq!(previews_seen.count(), 0, "{to_bob:?}");
    previews.set(FeatureState::Enabled, &[], &[]).await;
    let back = in_history(&mut bob, general, kept.id).await;
    assert!(back.link_preview.is_some());
    let still_gone = in_history(&mut bob, general, gone.id).await;
    assert_eq!(still_gone.link_preview, None);
    previews.server.shutdown().await;
}
