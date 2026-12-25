//! Around a share, end to end against a real server: what leaves the client
//! before "Share" (F486), and a `screen` session lost under the sharer (F476).

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, ShareSource};

use super::Client;
use super::share::{participant, share, sharing_client, watch};
use super::share_faults::until;
use super::voice::join_salon;
use crate::app::intent::{Intent, ShareIntent};
use crate::app::runtime::ShareBackend;
use crate::app::view::PickerStageView;
use crate::media::fake::read_pattern;
use crate::media::fake_backend::FakeShareSystem;
use crate::media::fake_pickers::FakeWindowsPicker;
use crate::media::{SourceKey, SourceOption, SourceTitle};

/// Images after the loss of the session that only a resumed share gives: 4 s
/// at 30 per second, far more than what was still on its way.
const RESUMED: u32 = 120;

/// Number of the last image shown to `client`.
fn shown(client: &Client) -> Option<u32> {
    let frame = client.app.video().borrow().clone();
    frame.map(|frame| read_pattern(&frame).1)
}

/// F476: Alice's video link is lost, not her voice: her share is not stopped,
/// her source is not captured again, and Bob sees it go on without doing
/// anything. Nobody is told anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_resumes_when_the_session_of_the_sharer_is_lost() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let (mut alice, alice_system) = sharing_client(1).await;
    let (mut bob, _) = sharing_client(2).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    join_salon(&mut bob).await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    watch(&mut bob, alice_id, 1).await;

    for _ in 0..2 {
        let before = shown(&bob).expect("image of the share");
        alice.app.sent().take_messages();
        alice.app.lose_screen_session();
        until("the share resumed", || {
            shown(&bob).is_some_and(|index| index > before + RESUMED)
        })
        .await;
        let sent = alice.app.sent().take_messages();
        let offers = sent
            .iter()
            .filter(|message| matches!(message, ClientMessage::SdpOffer { .. }));
        assert_eq!(offers.count(), 1, "a new session: {sent:?}");
        assert!(!stops_or_starts(&sent), "still the same share: {sent:?}");
    }
    assert_eq!(alice_system.capture_requests().len(), 1);
    let (mine, his) = (alice.views.borrow().clone(), bob.views.borrow().clone());
    assert!(
        mine.share
            .sending
            .as_ref()
            .is_some_and(|sending| sending.live)
    );
    assert!(mine.notice.is_none() && his.notice.is_none());

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

fn stops_or_starts(sent: &[ClientMessage]) -> bool {
    sent.iter().any(|message| {
        matches!(
            message,
            ClientMessage::StartShare { .. } | ClientMessage::StopShare { .. }
        )
    })
}

/// The picker opens on its sources.
async fn list_sources(client: &mut Client) {
    client.send(Intent::Share(ShareIntent::Open));
    client
        .wait("sources listed", |view| {
            let picker = view.share.picker.as_ref();
            picker.is_some_and(|picker| matches!(picker.stage, PickerStageView::List(_)))
        })
        .await;
}

/// F486: the choice of a source, its quality and its cancellation send nothing
/// at all to the server. Witness: the same record sees the share announced.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn choosing_a_source_tells_the_server_nothing() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let window = SourceOption {
        key: SourceKey(3),
        kind: ShareSource::Window,
        title: SourceTitle::Window("Notes".to_owned()),
        process: None,
    };
    let picker = Arc::new(FakeWindowsPicker::new(vec![window]));
    let backend = ShareBackend {
        picker: Arc::clone(&picker) as _,
        codecs: Arc::new(FakeShareSystem::new(3)),
    };
    let mut alice = Client::launch_sharing(backend).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    alice
        .wait("\"Share\" offered", |view| {
            let button = view.share.button.as_ref();
            button.is_some_and(|button| button.enabled)
        })
        .await;

    alice.app.sent().take_messages();
    list_sources(&mut alice).await;
    alice.send(Intent::Share(ShareIntent::ToggleSmoothness));
    alice.send(Intent::Share(ShareIntent::CancelPicker));
    alice
        .wait("picker closed", |view| view.share.picker.is_none())
        .await;
    list_sources(&mut alice).await;
    let sent = alice.app.sent().take_messages();
    assert!(sent.is_empty(), "told to the server: {sent:?}");
    assert!(picker.captures.started().is_empty());

    alice.send(Intent::Share(ShareIntent::Pick(0)));
    alice
        .wait("shared", |view| {
            let sending = view.share.sending.as_ref();
            sending.is_some_and(|sending| sending.live)
        })
        .await;
    assert!(stops_or_starts(&alice.app.sent().take_messages()));

    alice.shutdown().await;
    server.shutdown().await;
}
