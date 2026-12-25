//! Tests of an encoding thread, one look at a time: what changes between the
//! look and the encoding.

use disvoice_protocol::{VideoBitrate, WantedVersions};

use super::super::hub::{NewSound, Takeover};
use super::*;
use crate::media::fake::pattern;
use crate::media::fake_backend::FakeShareSystem;
use crate::media::pacing::Smoothness;
use crate::media::{FrameSize, VideoFrame};
use crate::voice::screen_transport::fake::{FakeSession, Handed};

const FULL: VideoVersion = VideoVersion::Full;

fn image(index: u32) -> VideoFrame {
    pattern(FrameSize::new(320, 180).unwrap(), 1, index)
}

/// Worker of the full version, its hub fed by a source, and a session where
/// someone receives it.
fn rig() -> (VideoWorker, Arc<Hub>, SourceNumber, FakeSession) {
    let hub = Arc::new(Hub::new(VideoBitrate::DEFAULT, Duration::ZERO));
    let session = plugged(&hub);
    let takeover = Takeover {
        sound: NewSound::Replaced(None),
        smoothness: Smoothness::Standard,
    };
    let source = hub.take_over(Some(image(1)), takeover);
    let worker = VideoWorker::new(
        FULL,
        Arc::clone(&hub),
        Arc::new(FakeShareSystem::new(1)),
        Arc::default(),
        Pacing::new(FULL, Smoothness::Standard, VideoBitrate::DEFAULT),
    );
    (worker.unwrap(), hub, source, session)
}

fn plugged(hub: &Hub) -> FakeSession {
    let session = FakeSession::new(hub.bell(), 8);
    let outlet = session.outlet();
    outlet
        .signals()
        .want(&WantedVersions::new(vec![FULL]).unwrap());
    hub.plug(Some(outlet));
    session
}

/// F456: an image captured while the previous one was about to be repeated is
/// dated before that repeat, but goes out after it: the stream does not go
/// back.
#[test]
fn an_image_captured_during_a_repeat_does_not_take_the_stream_back() {
    let (mut worker, hub, source, mut session) = rig();
    worker.step(hub.glance().unwrap());
    // Time of the first repeat of the still image.
    std::thread::sleep(Duration::from_millis(120));
    let look = hub.glance().unwrap();
    hub.push(source, image(9));
    worker.step(look);
    // Time of the next image, at 30 per second.
    std::thread::sleep(Duration::from_millis(40));
    worker.step(hub.glance().unwrap());

    let mut instants = Vec::new();
    while let Some(Handed::Picture(_, encoded)) = session.next() {
        instants.push(encoded.timestamp());
    }
    assert_eq!(instants.len(), 3);
    assert!(instants.is_sorted_by(|a, b| a < b), "{instants:?}");
}

/// F476: the bitrate of a share that resumes does not depend on the link that
/// was lost.
#[test]
fn the_estimate_of_a_lost_session_is_forgotten_with_it() {
    let (mut worker, hub, _, session) = rig();
    session.estimate(500);
    worker.step(hub.glance().unwrap());
    let slow = worker.pacing.target(Instant::now());
    let _next = plugged(&hub);
    worker.step(hub.glance().unwrap());
    let fresh = worker.pacing.target(Instant::now());
    assert!(slow.bitrate_kbps < 500 && fresh.bitrate_kbps == 4_000);
}
