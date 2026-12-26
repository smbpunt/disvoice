//! What the tests of the outgoing share are made of.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{ShareSource, VideoLimits, VideoVersion, WantedVersions};

use super::super::{PreparedShare, ShareInputs, ShareSender};
use crate::media::fake::{pattern, read_pattern};
use crate::media::{
    CaptureRequest, Delivery, EncodedFrame, EncoderTarget, FrameKind, FrameSink, FrameSize,
    MediaError, ScreenSource, ShareAudioSource, ShareQuality, VideoCodecs, VideoDecoder,
    VideoEncoder, VideoFrame,
};
pub(super) use crate::voice::screen_transport::fake::FakeSession;
use crate::voice::screen_transport::fake::Handed;

pub(super) const FULL: VideoVersion = VideoVersion::Full;
pub(super) const LIGHT: VideoVersion = VideoVersion::Light;

/// Wide, for a loaded machine: it only bounds a failure.
pub(super) const WAIT: Duration = Duration::from_secs(20);

/// Observation of an absence.
pub(super) const QUIET: Duration = Duration::from_millis(250);

/// Larger than the light version, so that the size tells them apart.
pub(super) fn size() -> FrameSize {
    FrameSize::new(1280, 720).unwrap()
}

/// Waits for `seen`.
pub(super) fn until(what: &str, mut seen: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !seen() {
        assert!(Instant::now() < deadline, "never seen: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn versions(list: &[VideoVersion]) -> WantedVersions {
    WantedVersions::new(list.to_vec()).unwrap()
}

/// Source whose images the test pushes itself.
#[derive(Clone)]
pub(super) struct Hand {
    pub(super) tag: u8,
    state: Arc<Mutex<HandState>>,
}

#[derive(Default)]
struct HandState {
    sinks: Vec<FrameSink>,
    requests: Vec<CaptureRequest>,
    /// Does not open.
    broken: bool,
}

impl Hand {
    pub(super) fn new(tag: u8) -> Self {
        Self {
            tag,
            state: Arc::default(),
        }
    }

    pub(super) fn broken(tag: u8) -> Self {
        let hand = Self::new(tag);
        hand.state.lock().unwrap().broken = true;
        hand
    }

    /// Entry of the last capture.
    pub(super) fn sink(&self) -> FrameSink {
        let state = self.state.lock().unwrap();
        state.sinks.last().expect("capture started").clone()
    }

    /// Pushes the image `index`, dated at 30 per second from zero.
    pub(super) fn push(&self, index: u32) -> Delivery {
        self.sink().push(pattern(size(), self.tag, index))
    }

    pub(super) fn requests(&self) -> Vec<CaptureRequest> {
        self.state.lock().unwrap().requests.clone()
    }
}

impl ScreenSource for Hand {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        let mut state = self.state.lock().unwrap();
        if state.broken {
            return Err(MediaError::Unavailable("source gone".into()));
        }
        state.requests.push(request);
        state.sinks.push(sink);
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(self.clone())
    }
}

/// An image given to an encoder, or handed to the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shot {
    pub(super) version: VideoVersion,
    pub(super) tag: u8,
    pub(super) index: u32,
    pub(super) keyframe: bool,
    pub(super) at: Duration,
}

/// Codecs whose encoders write down every image they are given.
#[derive(Default)]
pub(super) struct Notebook {
    pub(super) shots: Mutex<Vec<Shot>>,
    /// Size of each of these images.
    pub(super) sizes: Mutex<Vec<FrameSize>>,
    pub(super) targets: Mutex<Vec<EncoderTarget>>,
    /// Encoders open now.
    pub(super) open: AtomicUsize,
    /// Images each encoder holds before giving one.
    pub(super) late: usize,
    /// Encoders still to refuse.
    pub(super) refusals: AtomicUsize,
}

impl Notebook {
    pub(super) fn shots(&self) -> Vec<Shot> {
        self.shots.lock().unwrap().clone()
    }

    /// Size of the images encoded, from the `from`th on.
    pub(super) fn sizes_since(&self, from: usize) -> Vec<FrameSize> {
        self.sizes.lock().unwrap()[from..].to_vec()
    }
}

/// The codecs themselves, shared with the test.
pub(super) struct NoteCodecs(pub(super) Arc<Notebook>);

impl VideoCodecs for NoteCodecs {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        let refused = self
            .0
            .refusals
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            });
        if refused.is_ok() {
            return Err(MediaError::Unavailable("no encoder left".into()));
        }
        self.0.open.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(NoteEncoder {
            notebook: Arc::clone(&self.0),
            held: Vec::new(),
        }))
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Err(MediaError::Unavailable("nothing to decode".into()))
    }
}

struct NoteEncoder {
    notebook: Arc<Notebook>,
    held: Vec<EncodedFrame>,
}

impl VideoEncoder for NoteEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let (tag, index) = read_pattern(frame);
        let version = if frame.size() == size() { FULL } else { LIGHT };
        self.notebook.sizes.lock().unwrap().push(frame.size());
        self.notebook.shots.lock().unwrap().push(Shot {
            version,
            tag,
            index,
            keyframe: wanted == FrameKind::Key,
            at: frame.timestamp(),
        });
        let data = [&[tag], index.to_be_bytes().as_slice()].concat();
        let encoded = EncodedFrame::new(data, wanted, frame.timestamp())?;
        self.held.push(encoded);
        Ok((self.held.len() > self.notebook.late).then(|| self.held.remove(0)))
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.notebook.targets.lock().unwrap().push(target);
        Ok(())
    }
}

impl Drop for NoteEncoder {
    fn drop(&mut self) {
        self.notebook.open.fetch_sub(1, Ordering::Relaxed);
    }
}

/// An outgoing video, a share by default, and all that surrounds it.
pub(super) struct Rig<S = ShareSender> {
    pub(super) sender: S,
    pub(super) session: FakeSession,
    /// Pictures and sound frames handed to the session so far.
    pub(super) sent: Vec<Shot>,
    pub(super) sounds: Vec<u64>,
    /// The same sound frames, encoded.
    pub(super) heard: Vec<Vec<u8>>,
}

/// Opens `hand` in preview.
pub(super) async fn prepare(
    notebook: &Arc<Notebook>,
    hand: &Hand,
    audio: Option<Box<dyn ShareAudioSource>>,
) -> Result<PreparedShare, MediaError> {
    let inputs = ShareInputs {
        screen: hand.again(),
        audio,
        codecs: Arc::new(NoteCodecs(Arc::clone(notebook))),
        quality: ShareQuality::default(),
    };
    PreparedShare::start(inputs).await
}

impl Rig {
    /// "Share" on `prepared`, `age` after the start, for these versions.
    pub(super) fn share(prepared: PreparedShare, wanted: &[VideoVersion], age: Duration) -> Self {
        let limits = VideoLimits::default();
        let sender = ShareSender::start_aged(prepared, limits, versions(wanted), age);
        let mut sender = sender.unwrap();
        let session = FakeSession::new(sender.video.bell(), 10_000);
        sender.video.plug(session.outlet());
        Self::of(sender, session)
    }
}

impl<S> Rig<S> {
    /// `sender`, plugged into `session`.
    pub(super) fn of(sender: S, session: FakeSession) -> Self {
        Self {
            sender,
            session,
            sent: Vec::new(),
            sounds: Vec::new(),
            heard: Vec::new(),
        }
    }

    /// Reads what was handed over since the last time.
    pub(super) fn collect(&mut self) {
        while let Some(handed) = self.session.next() {
            match handed {
                Handed::Picture(version, frame) => self.sent.push(Shot {
                    version,
                    tag: frame.data()[0],
                    index: u32::from_be_bytes(frame.data()[1..].try_into().unwrap()),
                    keyframe: frame.is_keyframe(),
                    at: frame.timestamp(),
                }),
                Handed::Sound(frame) => {
                    self.sounds.push(frame.sequence);
                    self.heard.push(frame.payload);
                }
            }
        }
    }

    /// Pictures of a version handed over so far.
    pub(super) fn sent_on(&mut self, version: VideoVersion) -> Vec<Shot> {
        self.collect();
        let shots = self.sent.iter().filter(|shot| shot.version == version);
        shots.copied().collect()
    }

    /// Waits for `count` pictures of the source `tag` on each version.
    pub(super) fn wait_sent(&mut self, tag: u8, count: usize, on: &[VideoVersion]) {
        for version in on {
            until("pictures of the source", || {
                let sent = self.sent_on(*version);
                sent.iter().filter(|shot| shot.tag == tag).count() >= count
            });
        }
    }
}
