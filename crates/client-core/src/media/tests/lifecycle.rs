//! End of life of the chain: dropped without `close`, or session lost under
//! a share that is starting. Without a server: nothing needs to be negotiated.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_protocol::{ShareSource, UserId, VideoBitrate, WantedVersions};
use tokio::sync::mpsc;

use super::super::fake::pattern;
use super::super::traits::{CaptureRequest, Delivery, FrameSink, ShareAudioSink};
use super::watching::decoder;
use super::{FrameSize, PreparedShare, ScreenShare, ShareInputs, TestCodecs, WAIT};
use crate::media::views::ViewList;
use crate::media::{MediaError, ScreenSource, ShareAudioSource};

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

/// A3: dropped without `close`, the chain stops its encoding and
/// decoding threads and its task (socket and `Rtc` dropped).
#[tokio::test(flavor = "multi_thread")]
async fn a_chain_dropped_without_close_stops_everything() {
    let mut share = open().await;
    let probe = Probe::default();
    share
        .start_sharing(
            prepared(&probe).await,
            VideoBitrate::DEFAULT,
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
            VideoBitrate::DEFAULT,
            WantedVersions::default(),
        )
        .await;
    assert!(started.is_err());
    assert!(!share.is_sharing());
    assert_eq!(share.send_state(), None);
    probe.wait_closed().await;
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
            VideoBitrate::DEFAULT,
            WantedVersions::default(),
        )
        .await
        .unwrap();
    let mut ended = share.source_ended().expect("share in progress");
    assert!(!*ended.borrow());
    let sink = probe
        .frames
        .lock()
        .unwrap()
        .clone()
        .expect("capture started");
    sink.end();
    tokio::time::timeout(WAIT, ended.wait_for(|ended| *ended))
        .await
        .expect("end of the source signalled")
        .unwrap();
    share.stop_sharing().await;
    assert!(share.source_ended().is_none());
    probe.wait_closed().await;
    share.close().await;
}
