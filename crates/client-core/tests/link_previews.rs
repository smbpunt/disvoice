//! Link previews from end to end (F381, F391, F393, F397, F427): headless
//! clients and a real server whose loads reach a fake site. The preview
//! of a link arrives at two clients, its picture comes from the server;
//! a link in a spoiler shows and fetches nothing before it is revealed;
//! changing the first link changes the preview. The fake site only ever
//! sees the server; the clients only ever reach the server.

#![cfg(feature = "audio")]

mod common;
mod preview_world;

use disvoice_client_core::app::{AppView, PictureId};
use disvoice_client_core::app::{FilesIntent, Intent, PictureIntent};
use disvoice_protocol::MessageId;
use preview_world::{
    Member, OTHER, OTHER_TITLE, PAGE, PAGE_TITLE, World, card, card_title, identity, settle,
    without_preview,
};

/// The picture of the card under message `id`, once `member` fetched it.
async fn thumbnail_of(member: &Member, id: MessageId) -> Vec<u8> {
    let view = member
        .sees("card with its thumbnail announced", |view| {
            card(view, id).is_some_and(|card| card.thumbnail.is_some())
        })
        .await;
    let thumbnail = card(&view, id).and_then(|card| card.thumbnail).unwrap();
    let near = PictureIntent::Near(vec![thumbnail.picture.clone()]);
    member.app.send(Intent::Files(FilesIntent::Pictures(near)));
    let fetched = |view: &AppView| {
        card(view, id)
            .and_then(|card| card.thumbnail)
            .and_then(|thumbnail| thumbnail.bytes)
    };
    let view = member
        .sees("thumbnail fetched", |view| fetched(view).is_some())
        .await;
    fetched(&view).unwrap().to_vec()
}

/// F391, F427: alice's link gets its preview at alice and at bob; its
/// picture comes from the server by its identifier. Every request the fake
/// site received came through the server's outbound network; the site's
/// real local port, quoted in the same message, saw no connection; each
/// client only opened connections to the server, through its relay.
#[tokio::test]
async fn a_preview_reaches_two_clients_and_the_site_sees_only_the_server() {
    let (alice_id, bob_id) = (identity(), identity());
    let world = World::start(&[&alice_id.0]).await;
    let (local_site, local_hits) = world.fake.site.listen().await;
    let alice = world.join(alice_id.1, "alice").await;
    let bob = world.join(bob_id.1, "bob").await;

    let text = format!("regardez {PAGE} et http://{local_site}/page");
    alice.write(&text);
    let id = alice.message("regardez").await;
    for member in [&alice, &bob] {
        member
            .sees("the card of the page", |view| {
                card_title(view, id).as_deref() == Some(PAGE_TITLE)
            })
            .await;
    }
    let before = bob.relay.connections();
    let bytes = thumbnail_of(&bob, id).await;
    assert!(!bytes.is_empty());
    assert!(
        bob.relay.connections() > before,
        "the picture came from the server, through bob's relay"
    );
    let card = card(&bob.app.views().borrow(), id).unwrap();
    assert!(matches!(
        card.thumbnail.unwrap().picture,
        PictureId::Preview(_)
    ));

    settle().await;
    let requests = world.fake.site.requests();
    assert_eq!(world.paths(), ["/page", "/image.png"]);
    assert_eq!(
        world.fake.net.connections(),
        requests.len(),
        "each request of the site came through the server's network"
    );
    assert_eq!(
        local_hits.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "no client contacted the address of a link"
    );
    for request in &requests {
        assert_eq!(request.header("host"), Some("site.example"));
    }
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    world.server.shutdown().await;
}

/// F393: the preview of a link in a spoiler shows nothing at bob, and his
/// client fetches nothing for it, until he reveals the spoiler; then the
/// card shows and its picture comes.
#[tokio::test]
async fn a_spoiled_link_shows_and_fetches_nothing_before_it_is_revealed() {
    let (alice_id, bob_id) = (identity(), identity());
    let world = World::start(&[]).await;
    let alice = world.join(alice_id.1, "alice").await;
    let bob = world.join(bob_id.1, "bob").await;

    let (mut watcher, _watcher_dir) = preview_world::watcher(&world).await;
    alice.write(&format!("attention ||{PAGE}||"));
    let id = bob.message("attention").await;
    let thumbnail = preview_world::first_thumbnail(&mut watcher).await;
    settle().await;
    let view = bob.app.views().borrow().clone();
    assert!(without_preview(&view, id), "hidden by the spoiler");
    // Even asked for, the picture of a hidden preview is not fetched.
    let before = bob.relay.connections();
    let near = PictureIntent::Near(vec![thumbnail]);
    bob.app.send(Intent::Files(FilesIntent::Pictures(near)));
    settle().await;
    assert_eq!(
        bob.relay.connections(),
        before,
        "nothing fetched while hidden"
    );

    bob.app.send(Intent::RevealSpoiler(id, 0));
    bob.sees("the card, revealed", |view| {
        card_title(view, id).as_deref() == Some(PAGE_TITLE)
    })
    .await;
    assert_eq!(bob.relay.connections(), before, "nothing fetched yet");
    thumbnail_of(&bob, id).await;
    assert!(bob.relay.connections() > before);
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    world.server.shutdown().await;
}

/// F397: alice changes the first link of her message: the old card goes
/// at bob, and the new one comes, loaded like for a new message.
#[tokio::test]
async fn changing_the_first_link_changes_the_preview() {
    let (alice_id, bob_id) = (identity(), identity());
    let world = World::start(&[]).await;
    let alice = world.join(alice_id.1, "alice").await;
    let bob = world.join(bob_id.1, "bob").await;

    alice.write(&format!("lien {PAGE}"));
    let id = alice.message("lien").await;
    bob.sees("first card", |view| {
        card_title(view, id).as_deref() == Some(PAGE_TITLE)
    })
    .await;
    alice.app.send(Intent::StartEdit(id));
    alice.write(&format!("lien {OTHER}"));
    bob.sees("the new card", |view| {
        card_title(view, id).as_deref() == Some(OTHER_TITLE)
    })
    .await;
    assert!(world.paths().contains(&"/autre".to_owned()));
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    world.server.shutdown().await;
}
