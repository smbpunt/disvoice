//! The webcam of someone else, watched end to end: the width at which it is
//! drawn decides the version asked of the server, then received (F468).

use std::time::{Duration, Instant};

use disvoice_protocol::{ClientMessage, VideoDefinition, VideoRequest, ViewVersion};

use super::super::share::sharing_client;
use super::super::share_faults::until;
use super::super::voice::join_salon;
use super::super::{Client, WAIT};
use super::stage::Stage;
use crate::app::intent::{Intent, VideoIntent, WebcamIntent};
use crate::app::video_plan::DrawnSize;
use crate::app::view::{CameraPreviewView, WebcamSendingView};
use crate::media::{FrameSize, VideoId};

/// Watches this webcam as soon as it is known to be on.
async fn watch(client: &Client, video: VideoId) {
    let watched = async {
        while client.views.borrow().share.viewers.is_empty() {
            client.send(Intent::Video(VideoIntent::Watch(video)));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let watched = tokio::time::timeout(WAIT, watched).await;
    watched.expect("webcam watched");
}

/// Size of the last picture received.
fn received(client: &Client) -> Option<FrameSize> {
    let videos = client.app.videos();
    let picture = videos.borrow().first()?.pictures.borrow().clone();
    picture.map(|picture| picture.size())
}

/// Versions asked of the only video watched, since the last call.
fn asked(client: &Client) -> Vec<ViewVersion> {
    let sent = client.app.sent().take_messages().into_iter();
    let views = sent.filter_map(|message| match message {
        ClientMessage::Video(VideoRequest::SetVideoViews { views }) => Some(views),
        _ => None,
    });
    let versions = views.map(|views| views.as_slice()[0].version);
    versions.collect()
}

/// Small, the webcam comes light; enlarged, in full, once the resize is over
/// and without anything else happening; reduced again, light.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_drawn_larger_is_received_in_full() {
    let mut stage = Stage::set().await;
    let (mut carole, _) = sharing_client(3).await;
    let server = stage.server.as_ref().expect("server running");
    carole.add_server(server, "carole").await;
    join_salon(&mut carole).await;
    stage.choose(1, VideoDefinition::P720);
    stage
        .alice
        .wait("the camera in the launcher", |view| {
            view.webcam.preview == CameraPreviewView::Open
        })
        .await;
    stage.act(WebcamIntent::Share);
    stage.sending(WebcamSendingView::On).await;

    let video = VideoId {
        kind: disvoice_protocol::VideoKind::Webcam,
        ..VideoId::share(stage.alice_id)
    };
    watch(&carole, video).await;
    let full = FrameSize::of(VideoDefinition::P720);
    until("a light picture", || {
        received(&carole).is_some_and(|size| size.width() < full.width())
    })
    .await;
    assert!(asked(&carole).iter().all(|one| *one == ViewVersion::Light));

    let drawn = |size| Intent::Video(VideoIntent::Drawn(video, size));
    let start = Instant::now();
    for size in [DrawnSize::Large, DrawnSize::Small, DrawnSize::Large] {
        carole.send(drawn(size));
    }
    until("a full picture", || received(&carole) == Some(full)).await;
    assert!(start.elapsed() >= Duration::from_millis(250));
    assert_eq!(asked(&carole), [ViewVersion::Full], "asked once");
    carole.send(drawn(DrawnSize::Small));
    until("light again", || received(&carole) != Some(full)).await;
    assert_eq!(asked(&carole), [ViewVersion::Light]);

    carole.shutdown().await;
    stage.end().await;
}
