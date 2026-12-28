//! One's own webcam end to end, from the application, against a real server and
//! with fake cameras: nothing before "Share" (F486), one capture for the
//! launcher and the channel, changes while it is on (F456, F471), and the video
//! link lost under it (F476). What turns it off is in [`ends`], what is said of it in [`lost`], the launcher with
//! every kind of source in [`launcher`].

mod admin;
mod call;
mod change;
mod ends;
mod launcher;
mod lost;
mod stage;
mod watched;

use std::time::{Duration, Instant};

use disvoice_protocol::{ClientMessage, VideoDefinition, VideoKind, VideoLimits, WebcamDefinition};

use super::share::share;
use super::share_faults::until;
use crate::app::intent::LauncherIntent;
use crate::app::view::{CameraPreviewView, WebcamSendingView};
use crate::media::FrameSize;
use crate::media::fake::camera::Light;
use stage::{QUIET, SCREEN, Stage, about_webcam};

/// F486: the camera seen in the launcher, changed, closed and chosen again:
/// nothing is encoded and nothing at all is told to the server. Witness: the
/// same records see the webcam once "Share" is clicked, and its first image was
/// captured after the click although the camera delivers late.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_leaves_the_client_before_share() {
    let mut stage = Stage::set().await;
    stage.cameras.deliver_after(Duration::from_millis(300));
    // What the entry into voice still had to say.
    tokio::time::sleep(QUIET).await;
    stage.alice.app.sent().take_messages();
    stage.preview(1).await;
    stage.choose(1, VideoDefinition::P1080);
    stage.preview(2).await;
    stage.launcher(LauncherIntent::Close);
    stage.off(2).await;
    stage.preview(1).await;
    tokio::time::sleep(QUIET).await;
    let sent = stage.alice.app.sent().take_messages();
    assert!(sent.is_empty(), "told to the server: {sent:?}");
    assert!(stage.codecs.shots().is_empty(), "encoded before \"Share\"");

    let click = Instant::now();
    stage.share();
    stage.sending(WebcamSendingView::On).await;
    stage.bob_watches(&[VideoKind::Webcam]).await;
    stage.codecs.films(1).await;
    let sent = stage.alice.app.sent().take_messages();
    assert_eq!(sent.iter().filter(|sent| about_webcam(sent)).count(), 1);
    for shot in stage.codecs.shots() {
        assert_eq!(shot.0, 1);
        assert!(stage.cameras.captured_at(1, shot.1) >= click, "{shot:?}");
    }
    stage.end().await;
}

/// F486: the camera that films, chosen in the launcher: the same capture serves
/// both, and closing the launcher does not stop the webcam. F456, F471: its
/// definition changes without turning it off; refused, the previous one comes
/// back and the message says so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_launcher_and_the_channel_use_the_same_camera() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    stage.choose(1, VideoDefinition::P480);
    stage
        .alice
        .wait("same camera in the launcher", |view| {
            view.webcam.preview == CameraPreviewView::Shared
        })
        .await;
    let images = stage.alice.app.cameras().borrow().clone();
    assert!(images.preview.is_none() && images.sent.is_some());
    stage.launcher(LauncherIntent::Close);
    stage.codecs.films(1).await;
    assert_eq!(stage.cameras.lights(), [Light::On(1)], "one capture");

    stage.alice.app.sent().take_messages();
    stage.cameras.refuse(1, VideoDefinition::P1080, true);
    stage.choose(1, VideoDefinition::P1080);
    stage.share();
    stage
        .alice
        .wait("refusal said", |view| {
            view.webcam.sending == WebcamSendingView::On
                && view.notice.as_deref().is_some_and(|notice| {
                    notice.starts_with("Changement impossible, votre webcam continue")
                })
        })
        .await;
    stage.codecs.films(1).await;
    stage.choose(1, VideoDefinition::P720);
    stage.share();
    let codecs = stage.codecs.clone();
    let hd = FrameSize::of(VideoDefinition::P720);
    until("images in the new definition", || {
        codecs.shots().iter().any(|shot| shot.2 == hd)
    })
    .await;
    stage.sending(WebcamSendingView::On).await;
    let asked = [480, 1080, 480, 720].map(|height| (1, height));
    let heights = stage.cameras.asked().into_iter();
    let heights: Vec<_> = heights.map(|(tag, size)| (tag, size.height())).collect();
    assert_eq!(heights, asked);
    let sent = stage.alice.app.sent().take_messages();
    assert!(!sent.iter().any(about_webcam), "never off: {sent:?}");
    stage.end().await;
}

/// F456, F486: another camera while the webcam is on: nothing of it is encoded
/// before "Share"; then the first one is released.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_camera_replaces_the_one_that_films() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    stage.preview(2).await;
    stage.codecs.films(1).await;
    assert!(stage.codecs.shots().iter().all(|shot| shot.0 == 1));
    assert!(stage.cameras.is_on(1) && stage.cameras.is_on(2));

    stage.share();
    let cameras = stage.cameras.clone();
    until("the first camera released", || !cameras.is_on(1)).await;
    stage.codecs.films(2).await;
    let from = stage.codecs.shots().len();
    stage.codecs.films(2).await;
    assert!(stage.codecs.shots()[from..].iter().all(|shot| shot.0 == 2));
    assert!(stage.cameras.is_on(2));
    stage.sending(WebcamSendingView::On).await;
    stage.end().await;
}

/// F457, F476: the video link of Alice is lost, not her voice: her webcam and
/// her share both go on over the next one, without being announced again, and
/// her camera is not opened again. F473: limits lowered meanwhile apply.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_webcam_and_the_share_resume_when_the_video_link_is_lost() {
    let mut stage = Stage::set().await;
    share(&mut stage.alice).await;
    stage.preview(1).await;
    stage.share();
    stage.sending(WebcamSendingView::On).await;
    stage
        .bob_watches(&[VideoKind::Share, VideoKind::Webcam])
        .await;
    stage.codecs.films(1).await;
    stage.codecs.films(SCREEN).await;

    for _ in 0..2 {
        stage.alice.app.sent().take_messages();
        stage.alice.app.lose_screen_session();
        let (sent, offered) = (stage.alice.app.sent().clone(), std::cell::Cell::new(false));
        let messages = std::cell::RefCell::new(Vec::new());
        until("a new session", || {
            messages.borrow_mut().extend(sent.take_messages());
            offered.set(
                messages
                    .borrow()
                    .iter()
                    .any(|message| matches!(message, ClientMessage::SdpOffer { .. })),
            );
            offered.get()
        })
        .await;
        stage.codecs.films(1).await;
        stage.codecs.films(SCREEN).await;
        let again = messages.borrow().iter().any(|message| {
            about_webcam(message) || matches!(message, ClientMessage::StartShare { .. })
        });
        assert!(!again, "{:?}", messages.borrow());
    }
    assert_eq!(stage.cameras.lights(), [Light::On(1)]);
    assert!(stage.alice.views.borrow().notice.is_none());
    stage.end().await;
}

/// F473: limits lowered by an administrator while Alice films: her camera stays
/// open as it is, her images go out smaller.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowered_limits_apply_to_the_webcam_that_films() {
    let mut stage = Stage::set().await;
    stage.film(1).await;
    stage.choose(1, VideoDefinition::P720);
    stage.share();
    let hd = FrameSize::of(VideoDefinition::P720);
    let codecs = stage.codecs.clone();
    until("images in 720p", || {
        codecs.shots().iter().any(|shot| shot.2 == hd)
    })
    .await;
    let openings = stage.openings();
    let low = VideoLimits {
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        ..VideoLimits::default()
    };
    stage.set_limits(low).await;
    let small = hd.fit_within(FrameSize::of(VideoDefinition::P480));
    until("images in 480p", || {
        codecs.shots().last().is_some_and(|shot| shot.2 == small)
    })
    .await;
    assert_eq!(stage.openings(), openings);
    stage.end().await;
}
