//! Screen share end to end when things go wrong, against a real
//! server: video session lost then reopened, decoder down, image
//! too heavy for the ceiling (F125), channel share limit (F118).

use std::sync::Arc;

use disvoice_protocol::{ShareSource, UserId};

use super::share::{
    client_on, feed, frame_tagged, participant, share, share_offered, sharing_client, watch,
};
use super::voice::join_salon;
use super::{Client, WAIT};
use crate::app::intent::{Intent, ShareIntent, VideoIntent};
use crate::app::runtime::ShareBackend;
use crate::app::view::PickerStageView;
use crate::media::VideoId;
use crate::media::fake_backend::FakeShareSystem;
use crate::media::fake_pickers::FakeMacPicker;

/// Waits for the shown image to disappear, then come back with the pattern
/// `tag`: the session was reopened and the share requested again.
async fn image_comes_back(client: &Client, sharer: UserId, tag: u8) {
    let mut feed = feed(client, sharer);
    let cleared = tokio::time::timeout(WAIT, async {
        while feed.next().await.expect("engine running").is_some() {}
    });
    client.app.lose_screen_session();
    cleared.await.expect("image removed during the recovery");
    frame_tagged(client, sharer, tag).await;
}

/// Video session lost under Bob (like an ICE failure): a new
/// session opens, the share is requested again (`set_video_views`) and the image
/// comes back, without a message.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_screen_session_is_reopened_and_the_image_comes_back() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    watch(&mut bob, alice_id, 1).await;

    image_comes_back(&bob, alice_id, 1).await;
    let view = bob.views.borrow().clone();
    assert!(view.notice.is_none(), "silent resume: {view:?}");
    let viewer = view.share.viewers.first().expect("share still watched");
    assert_eq!(viewer.video, VideoId::share(alice_id));

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Decoder impossible to create when watching: the failure is said, the
/// server stops sending (empty `set_video_views`), nothing stays displayed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_decoder_failure_is_explained() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) = sharing_client(1).await;
    let (mut bob, bob_system) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    share_offered(&mut bob, alice_id).await;

    bob_system.break_decoder();
    bob.send(Intent::Video(VideoIntent::Watch(VideoId::share(alice_id))));
    bob.wait("failure said", |view| {
        view.share.viewers.is_empty()
            && view.notice.as_deref()
                == Some(
                    "Impossible d'afficher le partage : codec vidéo : décodeur de test en panne",
                )
    })
    .await;
    assert!(bob.app.videos().borrow().is_empty());

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F125: key frames too heavy for the server's ceiling: the poll
/// of the send state tells the sharer, in plain words, as soon as someone
/// watches (nothing is encoded before, F468).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_too_large_for_the_cap_is_reported_to_the_sharer() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let (mut alice, _alice_system) =
        client_on(FakeShareSystem::new(1).with_bloated_keyframes()).await;
    let (mut bob, _) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    share_offered(&mut bob, alice_id).await;
    bob.send(Intent::Video(VideoIntent::Watch(VideoId::share(alice_id))));
    alice
        .wait("heavy image signalled", |view| {
            view.share
                .sending
                .as_ref()
                .and_then(|sending| sending.error.as_deref())
                .is_some_and(|error| error.contains("Mbit/s"))
        })
        .await;
    // Nobody receives it any more: nothing is refused either.
    bob.send(Intent::Video(VideoIntent::StopWatching(VideoId::share(
        alice_id,
    ))));
    alice
        .wait("no more error", |view| {
            let sending = view.share.sending.as_ref();
            sending.is_some_and(|sending| sending.error.is_none())
        })
        .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F118: three shares in progress in the room; the fourth is refused
/// by the server, and the refusal is said in plain words.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fourth_share_in_a_channel_is_refused_by_the_server() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let mut clients = Vec::new();
    for (tag, name) in [(1, "alice"), (2, "bob"), (3, "carole"), (4, "dave")] {
        let (mut client, _system) = sharing_client(tag).await;
        client.add_server(&server, name).await;
        join_salon(&mut client).await;
        clients.push(client);
    }
    let (sharing, last) = clients.split_at_mut(3);
    for client in sharing.iter_mut() {
        share(client).await;
    }
    let dave = &mut last[0];
    dave.wait("trois partages vus", |view| {
        super::share::shares(view).len() == 3
    })
    .await;
    dave.send(Intent::Share(ShareIntent::Open));
    dave.wait("system picker to open", |view| {
        view.share
            .picker
            .as_ref()
            .is_some_and(|picker| picker.stage == PickerStageView::System)
    })
    .await;
    dave.send(Intent::Share(ShareIntent::OpenSystemPicker));
    dave.wait("refus dit", |view| {
        view.share.sending.is_none()
            && view.notice.as_deref()
                == Some("Partage refusé : trois partages sont déjà en cours dans ce canal")
    })
    .await;

    for client in clients {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// F448: the system picker answers after the choice was abandoned: the
/// source is dropped without ever being captured, and nothing is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_late_answer_of_the_system_picker_starts_no_capture() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let picker = Arc::new(FakeMacPicker::default());
    let backend = ShareBackend {
        picker: Arc::clone(&picker) as _,
        codecs: Arc::new(FakeShareSystem::new(1)),
        cameras: None,
    };
    let mut alice = Client::launch_sharing(backend).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;

    for (opening, tag) in [(1, 7), (2, 8)] {
        alice.send(Intent::Share(ShareIntent::Open));
        alice
            .wait("system picker offered", |view| {
                view.share
                    .picker
                    .as_ref()
                    .is_some_and(|picker| picker.stage == PickerStageView::System)
            })
            .await;
        alice.send(Intent::Share(ShareIntent::OpenSystemPicker));
        until("system picker open", || picker.openings().len() == opening).await;
        // The first choice is abandoned before the answer, not the second.
        if opening == 1 {
            alice.send(Intent::Share(ShareIntent::CancelPicker));
            alice
                .wait("picker closed", |view| view.share.picker.is_none())
                .await;
        }
        picker.choose(tag, ShareSource::Window);
        if opening == 1 {
            until("late source dropped", || picker.captures.dropped() == [7]).await;
            assert!(picker.captures.started().is_empty());
            let view = alice.views.borrow().clone();
            assert!(view.notice.is_none() && view.share.sending.is_none());
        }
    }
    until("second choice captured", || {
        picker.captures.running() == [8]
    })
    .await;
    assert_eq!(picker.captures.started(), [8]);

    alice.shutdown().await;
    server.shutdown().await;
}

/// Waits for something the fake system sees, not the view.
pub(super) async fn until(what: &str, seen: impl Fn() -> bool) {
    let polled = tokio::time::timeout(WAIT, async {
        while !seen() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    });
    polled
        .await
        .unwrap_or_else(|_| panic!("never seen: {what}"));
}
