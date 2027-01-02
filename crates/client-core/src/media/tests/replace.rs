//! Both versions of a share, another source under the viewers (F456, F468,
//! F486), and a still window whose first image is lost, against a real server.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, ServerMessage, ShareAudio, ShareSource, VideoEvent, VideoRequest, ViewAudio,
    ViewVersion,
};
use tokio::sync::mpsc;

use super::super::fake::{NoShareAudio, StereoBeep, TestPattern, pattern, read_pattern};
use super::proxy::LossyProxy;
use super::{
    FrameSize, Peer, PreparedShare, ShareInputs, TestCodecs, WAIT, first_frame_of, frames_until,
    frames_while, server, small,
};
use crate::media::views::WantedVideo;
use crate::media::{
    CaptureRequest, FrameSink, MediaError, ScreenSource, ShareAudioSource, ShareQuality, VideoId,
};
use crate::voice::IncomingFrame;

/// Observation of an absence.
const QUIET: Duration = Duration::from_millis(500);

/// Window where nothing moves: a single image.
pub(super) struct Still {
    size: FrameSize,
    tag: u8,
    sink: Option<FrameSink>,
}

impl Still {
    pub(super) fn new(size: FrameSize, tag: u8) -> Self {
        let sink = None;
        Self { size, tag, sink }
    }
}

impl ScreenSource for Still {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, _request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        sink.push(pattern(self.size, self.tag, 1));
        self.sink = Some(sink);
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(Self::new(self.size, self.tag))
    }
}

/// Window where something moves.
struct Window(TestPattern);

impl ScreenSource for Window {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        self.0.start(request, sink)
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(Self(self.0.clone()))
    }
}

pub(super) async fn prepare(
    screen: Box<dyn ScreenSource>,
    audio: Box<dyn ShareAudioSource>,
    codecs: &Arc<TestCodecs>,
) -> PreparedShare {
    let inputs = ShareInputs {
        screen,
        audio: Some(audio),
        codecs: Arc::clone(codecs) as _,
        quality: ShareQuality::default(),
    };
    PreparedShare::start(inputs).await.unwrap()
}

impl Peer {
    /// Watches a share that someone else already watches.
    async fn join_viewers(&mut self, sharer: &Peer) -> mpsc::Receiver<IncomingFrame> {
        let (audio, received) = mpsc::channel(1_000);
        let offer = self.ask_view(Some(sharer.id()), &audio).await;
        self.negotiate(offer).await;
        received
    }

    /// Receives the light version of this share, its picture kept meanwhile.
    async fn take_light_version(&mut self, sharer: &Peer) {
        let (audio, _) = mpsc::channel(1);
        let light = WantedVideo {
            video: VideoId::share(sharer.id()),
            version: ViewVersion::Light,
            audio: ViewAudio::On,
        };
        self.show(&[light], &audio).await;
    }
}

/// The new source of a share, whose preview already runs.
async fn previewed(size: FrameSize, tag: u8) -> PreparedShare {
    let screen = Box::new(Window(TestPattern::new(size, tag)));
    let prepared = prepare(screen, Box::new(StereoBeep::default()), &Arc::default()).await;
    let mut preview = prepared.preview();
    let seen = tokio::time::timeout(WAIT, preview.wait_for(Option::is_some)).await;
    seen.expect("preview of the new source").unwrap();
    prepared
}

/// The viewer comes to see `tag`, and nothing of the source before after it.
async fn sees_only_after(viewer: &Peer, tag: u8) {
    let seen = frames_while(viewer, |seen| {
        seen.iter().filter(|frame| frame.tag == tag).count() < 5
    })
    .await;
    let first = seen.iter().position(|frame| frame.tag == tag).unwrap();
    let after = &seen[first..];
    assert!(after.iter().all(|frame| frame.tag == tag), "{seen:?}");
}

/// F456, F468, F486: Bob watches the full version, Carol the light one, both
/// made on demand. Alice looks at another source, then shares it: each of them
/// sees it on the same tracks, without asking for anything, and nothing of the
/// first one after it. The sound goes on. Both watch through a proxy, which
/// says nothing of their links: on a loaded machine, the server would otherwise
/// serve Bob the light version on purpose (F487), and a wrong version could not
/// be told from it.
#[tokio::test(flavor = "multi_thread")]
async fn both_versions_follow_a_new_source_without_the_viewers_doing_anything() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    let mut carol = Peer::join(&server, "carol").await;
    for viewer in [&mut bob, &mut carol] {
        viewer.proxy = Some(LossyProxy::start().await);
    }
    let size = FrameSize::new(1280, 720).unwrap();
    alice
        .share_pattern(size, 1, Box::new(StereoBeep::default()))
        .await;
    let mut heard = bob.watch(&mut alice).await;
    // The full version already goes out: nothing new for Alice.
    let _carol_hears = carol.join_viewers(&alice).await;
    assert_eq!(first_frame_of(&bob, 1).await.size, size);
    first_frame_of(&carol, 1).await;
    carol.take_light_version(&alice).await;
    alice.follow_wanted().await;
    let light = FrameSize::new(960, 540).unwrap();
    frames_while(&carol, |seen| seen.iter().all(|frame| frame.size != light)).await;

    let prepared = previewed(size, 2).await;
    let before = frames_until(&bob, 5).await;
    assert!(before.iter().all(|frame| frame.tag == 1), "{before:?}");

    alice
        .request(ClientMessage::Video(VideoRequest::UpdateShare {
            source: prepared.source(),
            audio: prepared.audio(),
        }))
        .await;
    alice.share.replace_source(prepared).await.unwrap();
    for viewer in [&bob, &carol] {
        sees_only_after(viewer, 2).await;
    }
    assert_eq!(frames_until(&bob, 1).await[0].size, size);
    assert_eq!(frames_until(&carol, 1).await[0].size, light);
    let shown = alice.share.shared_frames().unwrap().borrow().clone();
    assert_eq!(read_pattern(&shown.unwrap()).0, 2, "my own share");
    bob.expect(|message| {
        matches!(
            message,
            ServerMessage::Video(VideoEvent::ShareUpdated { share })
                if share.source == ShareSource::Window && share.audio == ShareAudio::WithAudio
        )
    })
    .await;
    while heard.try_recv().is_ok() {}
    let frame = tokio::time::timeout(WAIT, heard.recv()).await;
    assert!(frame.expect("sound of the new source").is_some());
}

/// F468: a still window shared from its preview, whose key frame and first
/// repeats never reach the viewer: its image still arrives, although the window
/// gives no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_still_window_whose_first_image_is_lost_arrives_all_the_same() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    bob.proxy = Some(LossyProxy::start().await);
    let codecs = Arc::new(TestCodecs::default());
    let window = Box::new(Still::new(small(), 4));
    let prepared = prepare(window, Box::new(NoShareAudio), &codecs).await;
    let (_, offer) = alice.share(prepared).await;
    alice.negotiate(offer).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(codecs.encoded(), 0, "nobody watches");

    bob.proxy.as_ref().unwrap().cut_media(true);
    let _audio = bob.watch(&mut alice).await;
    let proxy = bob.proxy.as_ref().unwrap();
    let lost = tokio::time::timeout(WAIT, async {
        while proxy.dropped() < 5 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    lost.await.expect("first image sent, and lost");
    assert!(bob.pictures().borrow().is_none());
    proxy.cut_media(false);
    let first = first_frame_of(&bob, 4).await;
    assert!(first.psnr > 30.0 && first.index == 1, "{first:?}");
}
