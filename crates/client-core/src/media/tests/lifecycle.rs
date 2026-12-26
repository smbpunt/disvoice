//! End of life of the chain: dropped without `close`, or session lost under
//! a share that is starting. Without a server: nothing needs to be negotiated.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_protocol::{
    ShareAudio, ShareSource, UserId, VideoLimits, WantedVersions, WebcamDefinition,
};
use tokio::sync::mpsc;

use super::super::fake::camera::{FakeCameras, Light};
use super::super::fake::pattern;
use super::super::traits::{CaptureRequest, Delivery, FrameSink, ShareAudioSink};
use super::watching::decoder;
use super::{FrameSize, PreparedShare, ScreenShare, ShareInputs, TestCodecs, WAIT};
use crate::media::views::ViewList;
use crate::media::{Cameras, MediaError, ScreenSource, ShareAudioSource, SourceEnd};
use crate::state::WantedOfMine;

/// Screen source that keeps its entry, to see when the chain closes it.
#[derive(Clone, Default)]
struct Probe {
    frames: Arc<Mutex<Option<FrameSink>>>,
    audio: Arc<Mutex<Option<ShareAudioSink>>>,
}

impl Probe {
    /// Has the chain dropped the image and the sound?
    fn closed(&self) -> bool {
        let frame = pattern(FrameSize::new(64, 36).unwrap(), 1, 0);
        let frames = self.frames.lock().unwrap();
        let audio = self.audio.lock().unwrap();
        frames
            .as_ref()
            .is_some_and(|sink| sink.push(frame) == Delivery::Closed)
            && audio.as_ref().is_some_and(ShareAudioSink::is_closed)
    }

    async fn wait_closed(&self) {
        tokio::time::timeout(WAIT, async {
            while !self.closed() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("share threads stopped");
    }
}

impl ScreenSource for Probe {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, _request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        *self.frames.lock().unwrap() = Some(sink);
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(self.clone())
    }
}

impl ShareAudioSource for Probe {
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError> {
        *self.audio.lock().unwrap() = Some(sink);
        Ok(())
    }

    fn again(&self) -> Box<dyn ShareAudioSource> {
        Box::new(self.clone())
    }
}

async fn until(seen: impl Fn() -> bool) {
    let polled = tokio::time::timeout(WAIT, async {
        while !seen() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    polled.await.expect("released");
}

async fn open() -> ScreenShare {
    let me = UserId::new(1).unwrap();
    ScreenShare::open(IpAddr::V4(Ipv4Addr::LOCALHOST), me)
        .await
        .unwrap()
}

async fn prepared(probe: &Probe) -> PreparedShare {
    let inputs = ShareInputs {
        screen: Box::new(probe.clone()),
        audio: Some(Box::new(probe.clone())),
        codecs: Arc::new(TestCodecs::default()),
        quality: Default::default(),
    };
    PreparedShare::start(inputs).await.unwrap()
}

/// F454: another quality in the launcher takes over the sound of the capture it
/// replaces, without a cut; left out of the share, the sound is no longer
/// captured and the picture goes on.
#[tokio::test(flavor = "multi_thread")]
async fn the_sound_of_a_preview_goes_on_or_is_left_out() {
    let probe = Probe::default();
    let mut first = prepared(&probe).await;
    let silent = || {
        let sound = probe.audio.lock().unwrap();
        sound.as_ref().is_none_or(ShareAudioSink::is_closed)
    };
    let picture = probe.frames.lock().unwrap().clone().expect("captured");
    let image = || pattern(FrameSize::new(64, 36).unwrap(), 1, 0);
    let same = first.same_source().expect("not handed over");
    let quality = Default::default();
    let mut second = PreparedShare::start_again(same, quality).await.unwrap();
    second.take_sound(&mut first);
    drop(first);
    until(|| picture.push(image()) == Delivery::Closed).await;
    assert!(!silent(), "the same capture");
    assert_eq!(second.audio(), ShareAudio::WithAudio);

    second.mute();
    assert_eq!(second.audio(), ShareAudio::Silent);
    until(silent).await;
    let frames = probe.frames.lock().unwrap().clone().expect("captured");
    assert_ne!(frames.push(image()), Delivery::Closed);
}

/// F454, F456, F476: the sound is taken away from the share in progress, then
/// put back, its source being chosen once; the session lost, a change is made
/// all the same.
#[tokio::test(flavor = "multi_thread")]
async fn the_sound_of_a_share_is_left_out_then_put_back() {
    let probe = Probe::default();
    let heard = || {
        let sound = probe.audio.lock().unwrap();
        sound.as_ref().is_some_and(|sink| !sink.is_closed())
    };
    let quality = Default::default();
    let mut share = open().await;
    let limits = VideoLimits::default();
    let started = share.start_sharing(prepared(&probe).await, limits, WantedVersions::default());
    started.await.unwrap();
    let images = share.shared_frames().expect("shared");

    let same = share.same_source().expect("shared");
    let mut silent = PreparedShare::start_again(same, quality).await.unwrap();
    silent.mute();
    assert_eq!(silent.audio(), ShareAudio::Silent);
    assert!(heard(), "nothing changes before \"Share\"");
    share.replace_source(silent).await.unwrap();
    until(|| !heard()).await;

    let mut paused = share.close_keeping_videos().await.expect("share kept");
    let same = paused.same_source().expect("still shared");
    let back = PreparedShare::start_again(same, quality).await.unwrap();
    assert_eq!(back.audio(), ShareAudio::WithAudio);
    paused.replace_source(back).unwrap();
    assert!(heard());
    let after = paused.shared_frames().expect("still shared");
    assert!(images.same_channel(&after), "the same images to follow");
    paused.stop().await;
    probe.wait_closed().await;
}

/// A3: dropped without `close`, the chain stops its encoding and
/// decoding threads and its task (socket and `Rtc` dropped).
#[tokio::test(flavor = "multi_thread")]
async fn a_chain_dropped_without_close_stops_everything() {
    let mut share = open().await;
    let probe = Probe::default();
    share
        .start_sharing(
            prepared(&probe).await,
            VideoLimits::default(),
            WantedVersions::default(),
        )
        .await
        .unwrap();
    let (audio, _received) = mpsc::channel(16);
    let mut views = ViewList::default();
    views.watch(Some(UserId::new(2).unwrap()));
    let added = share.receive(views.wanted()).await.unwrap();
    let decoding = share.decode(&added[0], decoder(&Arc::default()).await, audio);
    decoding.await.unwrap();
    let mut frames = share.videos().remove(0).1;
    let mut session = share.connection_state();
    assert!(!probe.closed());

    drop(share);
    probe.wait_closed().await;
    // Task finished: the session state no longer has a sender; decoding
    // thread finished: the last image neither.
    let ended = tokio::time::timeout(WAIT, async {
        (
            session.changed().await.is_err(),
            frames.changed().await.is_err(),
        )
    });
    assert_eq!(ended.await.unwrap(), (true, true));
}

/// R2: a share that cannot be linked to the session (lost) is not
/// noted in progress, and its threads stop.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_that_cannot_start_leaves_nothing_behind() {
    let mut share = open().await;
    share.lose_session().await;
    let probe = Probe::default();
    let started = share
        .start_sharing(
            prepared(&probe).await,
            VideoLimits::default(),
            WantedVersions::default(),
        )
        .await;
    assert!(started.is_err());
    assert!(!share.is_sharing());
    assert_eq!(share.send_state(), None);
    probe.wait_closed().await;
}

/// F476, F486: a webcam turned on over a session that has just been lost goes
/// on with the next one, its camera opened once; given up, it is released.
#[tokio::test(flavor = "multi_thread")]
async fn a_webcam_turned_on_over_a_lost_session_waits_for_the_next_one() {
    let fake = FakeCameras::default();
    let cameras = Cameras::new(Arc::new(fake.clone()));
    let key = FakeCameras::key(1);
    let camera = cameras.open(&key, WebcamDefinition::MAX).await.unwrap();
    let mut share = open().await;
    share.lose_session().await;
    let codecs = Arc::new(TestCodecs::default());
    let limits = VideoLimits::default();
    let started = share.start_webcam(camera, codecs, limits, WantedVersions::default());
    assert!(started.await.is_err());
    assert!(share.is_filming());

    let paused = share.close_keeping_videos().await.expect("webcam kept");
    let mut next = open().await;
    let wanted = WantedOfMine::default();
    let offer = next.resume(paused, limits, wanted).await;
    assert!(offer.unwrap().is_some(), "tracks of the webcam");
    assert_eq!(fake.lights(), [Light::On(1)]);

    let paused = next.close_keeping_videos().await.expect("webcam kept");
    drop(paused);
    let released = tokio::time::timeout(WAIT, cameras.released());
    released.await.expect("still filming");
    assert!(!fake.is_on(1));
}

/// A source that stops by itself (window closed, screen unplugged) tells
/// the chain, which tells the caller; after the share stops, nothing
/// is followed any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_ends_by_itself_is_reported() {
    let mut share = open().await;
    assert!(share.source_ended().is_none());
    let probe = Probe::default();
    share
        .start_sharing(
            prepared(&probe).await,
            VideoLimits::default(),
            WantedVersions::default(),
        )
        .await
        .unwrap();
    let mut ended = share.source_ended().expect("share in progress");
    assert!(ended.borrow().is_none());
    let sink = probe
        .frames
        .lock()
        .unwrap()
        .clone()
        .expect("capture started");
    sink.end(SourceEnd::Closed);
    let why = tokio::time::timeout(WAIT, ended.wait_for(Option::is_some))
        .await
        .expect("end of the source signalled")
        .unwrap()
        .expect("said why");
    assert_eq!(why, SourceEnd::Closed);
    share.stop_sharing().await;
    assert!(share.source_ended().is_none());
    probe.wait_closed().await;
    share.close().await;
}
