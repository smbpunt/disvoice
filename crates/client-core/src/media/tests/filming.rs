//! The webcam of a participant next to their share (F457), and the limits of
//! the server lowered under both (F472, F473), against a real server that
//! judges what it relays.

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, ServerMessage, ShareDefinition, ShareEnd, VideoDefinition, VideoEvent,
    VideoKind, VideoLimits, VideoRequest, WebcamDefinition,
};
use disvoice_server::RunningServer;
use tokio::sync::mpsc;

use super::super::fake::NoShareAudio;
use super::super::fake::camera::{FakeCameras, Light};
use super::watching::{Seen, full, last, pictures_while};
use super::{Peer, WAIT, server, small};
use crate::media::{Cameras, FrameSize};

/// Label of the image of the share, and of the camera.
const SCREEN: u8 = 1;
const CAMERA: u8 = 5;

/// What the server tolerates of the old limits (2 s), and more.
const PAST_TOLERANCE: Duration = Duration::from_millis(2_500);

impl Peer {
    /// Webcam on, from its preview to the session, as the application does.
    async fn film(&mut self, cameras: &Cameras, definition: WebcamDefinition) {
        let camera = cameras.open(&FakeCameras::key(CAMERA), definition).await;
        let camera = camera.unwrap();
        self.request(ClientMessage::Video(VideoRequest::StartWebcam))
            .await;
        let limits = self.connection.welcome().server.video_limits;
        let started = self
            .share
            .start_webcam(
                camera,
                Arc::clone(&self.decoders) as _,
                limits,
                <_>::default(),
            )
            .await;
        self.negotiate(started.unwrap()).await;
    }

    async fn stop_film(&mut self) {
        self.share.stop_webcam().await;
        let user_id = self.id();
        self.request(ClientMessage::Video(VideoRequest::StopWebcam { user_id }))
            .await;
    }

    /// Waits for the next images of the video `kind` of `sharer`, until `done`.
    async fn sees(
        &self,
        sharer: &Peer,
        kind: VideoKind,
        done: impl Fn(&[Seen]) -> bool,
    ) -> Vec<Seen> {
        let mut pictures = self.pictures_of(full(sharer.id(), kind).video);
        last(&mut pictures);
        let seen = pictures_while(pictures, |seen| !done(seen)).await;
        let tag = match kind {
            VideoKind::Share => SCREEN,
            VideoKind::Webcam => CAMERA,
        };
        assert!(seen.iter().all(|frame| frame.tag == tag), "{seen:?}");
        seen
    }
}

/// Alice shares and films, Bob watches both.
async fn both(
    server: &RunningServer,
    fake: &FakeCameras,
    screen: FrameSize,
) -> (Peer, Cameras, Peer) {
    let mut alice = Peer::join(server, "alice").await;
    let mut bob = Peer::join(server, "bob").await;
    let cameras = Cameras::new(Arc::new(fake.clone()));
    alice
        .share_pattern(screen, SCREEN, Box::new(NoShareAudio))
        .await;
    let definition = WebcamDefinition::new(VideoDefinition::P720).unwrap();
    alice.film(&cameras, definition).await;
    let (audio, _) = mpsc::channel(1);
    let videos = [VideoKind::Share, VideoKind::Webcam].map(|kind| full(alice.id(), kind));
    bob.show(&videos, &audio).await;
    for _ in videos {
        alice.follow_wanted().await;
    }
    (alice, cameras, bob)
}

fn three(seen: &[Seen]) -> bool {
    seen.len() >= 3
}

/// F457: the screen and the webcam of the same person at once, on one session;
/// stopping one does not stop the other, whichever it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_and_a_webcam_go_out_together_and_stop_apart() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let fake = FakeCameras::with_formats(vec![small()]);
    let (mut alice, cameras, mut bob) = both(&server, &fake, small()).await;
    bob.sees(&alice, VideoKind::Share, three).await;
    bob.sees(&alice, VideoKind::Webcam, three).await;

    alice.stop_film().await;
    let released = tokio::time::timeout(WAIT, cameras.released());
    released.await.expect("camera released");
    assert_eq!(fake.lights(), [Light::On(CAMERA), Light::Off(CAMERA)]);
    bob.expect(|message| {
        let ServerMessage::Video(VideoEvent::WebcamStopped { user_id, .. }) = message else {
            return false;
        };
        *user_id == alice.id()
    })
    .await;
    bob.sees(&alice, VideoKind::Share, three).await;

    // The webcam again, then the share stopped under it.
    let definition = WebcamDefinition::new(VideoDefinition::P720).unwrap();
    alice.film(&cameras, definition).await;
    let (audio, _) = mpsc::channel(1);
    let webcam = full(alice.id(), VideoKind::Webcam);
    let screen = full(alice.id(), VideoKind::Share);
    bob.show(&[screen], &audio).await;
    bob.show(&[screen, webcam], &audio).await;
    alice.follow_wanted().await;
    bob.sees(&alice, VideoKind::Webcam, three).await;
    alice.share.stop_sharing().await;
    let user_id = alice.id();
    alice
        .request(ClientMessage::StopShare {
            user_id,
            reason: ShareEnd::Requested,
        })
        .await;
    bob.sees(&alice, VideoKind::Webcam, three).await;
    assert!(alice.share.is_filming() && !alice.share.is_sharing());
}

/// F472, F473: an administrator lowers the limits: the share and the webcam
/// under way are reduced without stopping, and still relayed once the server
/// refuses what is larger.
#[tokio::test(flavor = "multi_thread")]
async fn lowered_limits_apply_to_the_videos_under_way() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let fake = FakeCameras::default();
    let full_hd = FrameSize::FULL_HD;
    let (mut alice, _cameras, mut bob) = both(&server, &fake, full_hd).await;
    let [large, medium] = [VideoDefinition::P1080, VideoDefinition::P720].map(FrameSize::of);
    let small = medium.fit_within(FrameSize::of(VideoDefinition::P480));
    let reach = |size| move |seen: &[Seen]| seen.last().is_some_and(|frame| frame.size == size);
    bob.sees(&alice, VideoKind::Share, reach(large)).await;
    bob.sees(&alice, VideoKind::Webcam, reach(medium)).await;

    let token = server.admin_token().expect("first-start token");
    bob.request(ClientMessage::RedeemAdminToken { token }).await;
    let limits = VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        ..VideoLimits::default()
    };
    bob.request(ClientMessage::Video(VideoRequest::SetVideoLimits {
        limits: limits.into(),
    }))
    .await;
    let lowered = Instant::now();
    let told = alice
        .expect(|message| {
            matches!(
                message,
                ServerMessage::Video(VideoEvent::VideoLimitsChanged { .. })
            )
        })
        .await;
    let offer = alice.share.handle_server_message(&told).await.unwrap();
    assert!(offer.is_none(), "no renegotiation");
    for (kind, size) in [(VideoKind::Share, medium), (VideoKind::Webcam, small)] {
        bob.sees(&alice, kind, reach(size)).await;
        tokio::time::sleep(PAST_TOLERANCE.saturating_sub(lowered.elapsed())).await;
        let seen = bob.sees(&alice, kind, three).await;
        assert!(seen.iter().all(|frame| frame.size == size), "{seen:?}");
    }
    assert_eq!(fake.lights(), [Light::On(CAMERA)], "never opened again");
}
