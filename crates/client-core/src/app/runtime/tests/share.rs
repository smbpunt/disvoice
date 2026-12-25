//! Screen share end to end, from the application, against a real
//! server, with the fake share system (test pattern and codec):
//! share, watch and receive the image, two shares together, stop by an admin
//! (F117, F120, F124), closed source (F124), share without sound (F122).

use std::sync::Arc;

use disvoice_protocol::{ShareSource, UserId};

use super::admin::redeem;
use super::voice::join_salon;
use super::{Client, WAIT, channel};
use crate::app::intent::{Intent, ShareIntent, VideoIntent};
use crate::app::runtime::{ShareBackend, VideoFeed};
use crate::app::view::{AppView, PickerStageView, ShareItemView};
use crate::media::fake::read_pattern;
use crate::media::fake_backend::{FakePick, FakeShareSystem};
use crate::media::{
    CaptureRequest, Definition, PickRequest, ShareSupport, Smoothness, SourceKey, SourceOption,
    SourceTitle, UnavailableReason, VideoId,
};

/// Client with the fake share system, pattern `tag`.
pub(super) async fn sharing_client(tag: u8) -> (Client, Arc<FakeShareSystem>) {
    client_on(FakeShareSystem::new(tag)).await
}

/// Client with this fake share system.
pub(super) async fn client_on(system: FakeShareSystem) -> (Client, Arc<FakeShareSystem>) {
    let system = Arc::new(system);
    let backend = ShareBackend {
        picker: Arc::clone(&system) as _,
        codecs: Arc::clone(&system) as _,
        cameras: None,
    };
    (Client::launch_sharing(backend).await, system)
}

/// Shares displayed in the room.
pub(super) fn shares(view: &AppView) -> Vec<ShareItemView> {
    channel(view, "salon").map_or_else(Vec::new, |item| item.shares.clone())
}

/// Identifier of a room participant, from the channel list.
pub(super) async fn participant(client: &mut Client, name: &str) -> UserId {
    let view = client
        .wait("room participant", |view| {
            channel(view, "salon")
                .is_some_and(|item| item.participants.iter().any(|p| p.name == name))
        })
        .await;
    channel(&view, "salon")
        .and_then(|item| item.participants.iter().find(|p| p.name == name))
        .expect("participant")
        .user
}

/// Screen share, chosen in the "system picker".
pub(super) async fn share(client: &mut Client) {
    client
        .wait("\"Share\" offered", |view| {
            view.share
                .button
                .as_ref()
                .is_some_and(|button| button.enabled)
        })
        .await;
    client.send(Intent::Share(ShareIntent::Open));
    client
        .wait("system picker to open", |view| {
            view.share
                .picker
                .as_ref()
                .is_some_and(|picker| picker.stage == PickerStageView::System)
        })
        .await;
    client.send(Intent::Share(ShareIntent::OpenSystemPicker));
    client
        .wait("partage en cours", |view| {
            view.share
                .sending
                .as_ref()
                .is_some_and(|sending| sending.live)
        })
        .await;
}

/// Images of the share of `sharer`, as its place on screen follows them.
pub(super) fn feed(client: &Client, sharer: UserId) -> VideoFeed {
    VideoFeed::new(client.app.videos(), VideoId::share(sharer))
}

/// Waits for a decoded image of the pattern `tag` in the share of `sharer`.
pub(super) async fn frame_tagged(client: &Client, sharer: UserId, tag: u8) {
    let mut feed = feed(client, sharer);
    let seen = tokio::time::timeout(WAIT, async {
        loop {
            let picture = feed.next().await.expect("engine running");
            if picture.is_some_and(|picture| read_pattern(picture.frame()).0 == tag) {
                return;
            }
        }
    });
    seen.await.expect("pattern image received");
}

/// Waits until this share can be watched.
pub(super) async fn share_offered(client: &mut Client, sharer: UserId) {
    client
        .wait("share offered", |view| {
            shares(view)
                .iter()
                .any(|item| item.video == VideoId::share(sharer) && item.can_watch)
        })
        .await;
}

/// Watches the share of `sharer` and waits for its image.
pub(super) async fn watch(client: &mut Client, sharer: UserId, tag: u8) {
    share_offered(client, sharer).await;
    client.send(Intent::Video(VideoIntent::Watch(VideoId::share(sharer))));
    client
        .wait("share watched", |view| {
            let mut viewers = view.share.viewers.iter();
            viewers.any(|viewer| viewer.video == VideoId::share(sharer) && !viewer.waiting)
        })
        .await;
    frame_tagged(client, sharer, tag).await;
}

/// Alice shares, Bob watches and receives the image; an admin stops the
/// share: Alice and Bob see it (F117, F120, F124).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn alice_shares_bob_watches_and_an_admin_stops_it() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    let mut carole = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    redeem(&mut carole, &token.to_hex()).await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut carole, "alice").await;

    share(&mut alice).await;
    watch(&mut bob, alice_id, 1).await;

    carole
        .wait("\"Stop\" offered to the admin", |view| {
            shares(view).iter().any(|item| {
                item.video == VideoId::share(alice_id) && item.can_stop && !item.can_watch
            })
        })
        .await;
    carole.send(Intent::Share(ShareIntent::StopOther(alice_id)));
    alice
        .wait("Alice notified", |view| {
            view.share.sending.is_none()
                && view.notice.as_deref()
                    == Some("Un admin de « Chez nous » a arrêté votre partage d'écran")
        })
        .await;
    // Witness: he sees it, without a banner (F136).
    bob.wait("Bob sees it", |view| {
        view.share.viewers.is_empty() && shares(view).is_empty() && view.notice.is_none()
    })
    .await;
    assert!(bob.app.videos().borrow().is_empty(), "no more image shown");

    alice.shutdown().await;
    bob.shutdown().await;
    carole.shutdown().await;
    server.shutdown().await;
}

/// Bob watches one share then another with it (F461); the share without sound is signalled
/// (F122); a closed source stops the share, announced to all; leaving
/// voice stops the share.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_shares_silent_share_source_end_and_leaving_voice() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let (mut alice, alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    let (mut carole, _carole_system) = sharing_client(3).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    for client in [&mut alice, &mut bob, &mut carole] {
        join_salon(client).await;
    }
    let alice_id = participant(&mut bob, "alice").await;
    let carole_id = participant(&mut bob, "carole").await;

    alice_system.will_pick(FakePick::Pattern {
        tag: 1,
        audio: false,
    });
    share(&mut alice).await;
    let silent = alice.views.borrow().share.sending.clone();
    assert!(silent.is_some_and(|sending| sending.silent.is_some()));
    share(&mut carole).await;

    watch(&mut bob, alice_id, 1).await;
    let view = bob.views.borrow().clone();
    let viewer = view.share.viewers.first().expect("share watched");
    assert_eq!(
        viewer.status.as_deref(),
        Some("Sans son"),
        "share without sound signalled"
    );
    assert!(
        shares(&view)
            .iter()
            .any(|item| item.video == VideoId::share(alice_id) && item.silent)
    );
    // Added: each has its own image, and the first keeps the only sound asked
    // for (F463).
    watch(&mut bob, carole_id, 3).await;
    let view = bob.views.borrow().clone();
    assert!(shares(&view).iter().all(|item| item.watching));
    let heard: Vec<_> = view
        .share
        .viewers
        .iter()
        .map(|viewer| viewer.sound.as_ref().is_some_and(|sound| sound.on))
        .collect();
    assert_eq!(heard, [true, false]);
    frame_tagged(&bob, alice_id, 1).await;

    // The window shared by Alice closes.
    alice_system.end_source();
    alice
        .wait("share stopped and said", |view| {
            view.share.sending.is_none()
                && view.notice.as_deref()
                    == Some("La source partagée s'est fermée : partage arrêté")
        })
        .await;
    bob.wait("stop announced", |view| {
        !shares(view)
            .iter()
            .any(|item| item.video == VideoId::share(alice_id))
    })
    .await;

    // Carol leaves voice: her share stops, Bob no longer watches anything.
    carole.send(Intent::LeaveVoice);
    carole
        .wait("plus de partage", |view| view.share.sending.is_none())
        .await;
    bob.wait("partage parti", |view| {
        shares(view).is_empty() && view.share.viewers.is_empty()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    carole.shutdown().await;
    server.shutdown().await;
}

/// Picker drawn by the client (Windows): sources listed, choice
/// cancelled then choice of a window; system without share: button
/// unavailable with its reason (F129).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_drawn_picker_and_unavailable_system() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = super::server(data.path()).await;
    let window = |key: u64, title: &str| SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Window,
        title: SourceTitle::Window(title.to_owned()),
        process: Some("notes.exe".to_owned()),
    };
    let system = FakeShareSystem::new(1).with_sources(vec![window(7, "Notes"), window(8, "Plan")]);
    let (mut alice, alice_system) = client_on(system).await;
    let missing = UnavailableReason::MissingComponent {
        component: "Media Foundation",
    };
    let (mut bob, _) = client_on(FakeShareSystem::unavailable(ShareSupport::Unavailable(
        missing,
    )))
    .await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;

    let view = bob.views.borrow().clone();
    let button = view.share.button.as_ref().expect("button in voice");
    assert!(!button.enabled);
    assert_eq!(
        button.hint,
        "Partage d'écran indisponible : composant du système manquant : Media Foundation"
    );

    let listed = |view: &AppView| {
        view.share.picker.as_ref().is_some_and(
            |picker| matches!(&picker.stage, PickerStageView::List(items) if items.len() == 2),
        )
    };
    alice_system.will_pick(FakePick::Cancel);
    alice.send(Intent::Share(ShareIntent::Open));
    alice.wait("sources listed", listed).await;
    alice.send(Intent::Share(ShareIntent::Pick(0)));
    alice
        .wait("choice cancelled, without a message", |view| {
            view.share.picker.is_none() && view.share.sending.is_none() && view.notice.is_none()
        })
        .await;

    alice_system.will_pick(FakePick::Pattern {
        tag: 1,
        audio: true,
    });
    alice.send(Intent::Share(ShareIntent::Open));
    alice.wait("sources listed", listed).await;
    alice.send(Intent::Share(ShareIntent::ToggleDefinition));
    alice.send(Intent::Share(ShareIntent::ToggleSmoothness));
    alice.send(Intent::Share(ShareIntent::Pick(1)));
    alice
        .wait("window shared", |view| {
            view.share.sending.as_ref().is_some_and(|sending| {
                sending.live && sending.silent.is_none() && sending.label.contains("fenêtre")
            })
        })
        .await;
    // The chosen source is designated by its key, the quality (F121) arrives
    // all the way to the capture.
    assert_eq!(
        alice_system.picked(),
        [7, 8].map(|key| PickRequest::Listed(SourceKey(key)))
    );
    assert_eq!(
        alice_system.capture_requests().last(),
        Some(&CaptureRequest {
            max_size: Definition::Source.max_size(),
            frame_rate: Smoothness::Fluid.frame_rate(),
        })
    );

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
