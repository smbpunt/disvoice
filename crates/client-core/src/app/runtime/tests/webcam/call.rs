//! Webcams in the call end to end, against a real server: the others' received
//! from the entry and no longer once hidden (F478), mine in a mirror for me
//! alone (F480).

use disvoice_protocol::{ClientMessage, VideoKind, VideoRequest, VideoViews};

use super::super::Client;
use super::super::share::{share, sharing_client};
use super::super::share_faults::until;
use super::super::voice::join_salon;
use super::launcher::{in_a_mirror, straight};
use super::stage::{SCREEN, Stage};
use crate::app::intent::{Intent, LauncherIntent, VideoIntent};
use crate::app::runtime::WatchedVideos;
use crate::media::{VideoFrame, VideoId};

/// Last picture of this video.
fn picture(shown: &WatchedVideos, video: VideoId) -> Option<VideoFrame> {
    let shown = shown.borrow();
    let shown = shown.iter().find(|shown| shown.video == video)?;
    let picture = shown.pictures.borrow().clone()?;
    Some(VideoFrame::clone(picture.frame()))
}

/// Lists of views sent since the last call.
fn lists(client: &Client) -> Vec<VideoViews> {
    let sent = client.app.sent().take_messages().into_iter();
    let views = sent.filter_map(|message| match message {
        ClientMessage::Video(VideoRequest::SetVideoViews { views }) => Some(views),
        _ => None,
    });
    views.collect()
}

/// F480, F459: my webcam and my share side by side in the call: the camera in
/// a mirror, the screen not; what is encoded is never flipped, nor what the
/// others receive.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn my_webcam_in_the_call_is_mirrored_for_me_alone() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    share(&mut stage.alice).await;
    stage
        .bob_watches(&[VideoKind::Share, VideoKind::Webcam])
        .await;
    stage.launcher(LauncherIntent::Close);
    let own = stage.alice.app.own_videos();
    let (webcam, screen) = (
        VideoId::webcam(stage.alice_id),
        VideoId::share(stage.alice_id),
    );
    let read = |video, read: fn(&VideoFrame) -> u8| picture(&own, video).as_ref().map(read);
    until("both, each its own way", || {
        read(webcam, in_a_mirror) == Some(1) && read(screen, straight) == Some(SCREEN)
    })
    .await;
    assert_ne!(read(webcam, straight), Some(1));

    let (mut carole, _) = sharing_client(3).await;
    let server = stage.server.as_ref().expect("server running");
    carole.add_server(server, "carole").await;
    join_salon(&mut carole).await;
    let received = carole.app.videos();
    until("Alice the right way round", || {
        picture(&received, webcam).as_ref().map(straight) == Some(1)
    })
    .await;
    let shots = stage.codecs.shots();
    let sent = |shot: &(u8, _, _)| shot.0 == 1 || shot.0 == SCREEN;
    assert!(shots.iter().all(sent), "{shots:?}");
    carole.shutdown().await;
    stage.end().await;
}

/// F478: a webcam already on when one enters is received without a click;
/// hidden, nothing of it is asked for, and its pictures are gone; shown again,
/// it comes back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_is_received_from_the_entry_until_it_is_hidden() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    let webcam = VideoId::webcam(stage.alice_id);
    let (mut carole, _) = sharing_client(3).await;
    let server = stage.server.as_ref().expect("server running");
    carole.add_server(server, "carole").await;
    join_salon(&mut carole).await;
    let received = carole.app.videos();
    let seen = || picture(&received, webcam).as_ref().map(straight) == Some(1);
    until("the webcam of Alice", seen).await;

    lists(&carole);
    carole.send(Intent::Video(VideoIntent::HideWebcams));
    until("no longer received", || received.borrow().is_empty()).await;
    // The first list since, and the only one.
    until("the server told", || {
        let lists = lists(&carole);
        assert!(lists.iter().all(|list| list.as_slice().is_empty()));
        !lists.is_empty()
    })
    .await;
    carole.send(Intent::Video(VideoIntent::ShowWebcams));
    until("back", seen).await;
    carole.shutdown().await;
    stage.end().await;
}
