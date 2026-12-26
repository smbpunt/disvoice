//! Fake system for the share interface (tests): chosen
//! availability, client or system picker, test pattern and codec, and
//! a source that a test can stop like a closed window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::backend::{
    PickDone, PickError, PickRequest, PickedShare, ShareSupport, SourceKey, SourceOption,
    SourcePicker, VideoCodecs,
};
use super::fake::{NoShareAudio, OpenH264Decoder, OpenH264Encoder, StereoBeep, TestPattern};
use super::frame::{EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;
use super::source_picture::SourcePicture;
use super::traits::{
    CaptureRequest, FrameSink, ScreenSource, ShareAudioSource, SourceEnd, VideoDecoder,
    VideoEncoder,
};

/// How the fake picker answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FakePick {
    /// Labelled pattern, with or without sound.
    Pattern { tag: u8, audio: bool },
    /// The user closes the picker.
    Cancel,
}

/// Fake share system.
pub(crate) struct FakeShareSystem {
    support: ShareSupport,
    /// `Some`: picker drawn by the client, with these sources.
    sources: Option<Vec<SourceOption>>,
    pick: Mutex<FakePick>,
    /// Entry of the last started source, to stop it.
    last_sink: Arc<Mutex<Option<FrameSink>>>,
    /// Requests received by `pick`, in order.
    picked: Mutex<Vec<PickRequest>>,
    /// Capture requests received by the started sources (F121).
    requests: Arc<Mutex<Vec<CaptureRequest>>>,
    /// The next decoders are not created.
    broken_decoder: AtomicBool,
    /// The decoders take time to open, until this ends.
    slow_decoder: AtomicBool,
    /// Inflated key frames, too heavy for any ceiling (F125).
    bloated: bool,
}

impl FakeShareSystem {
    /// Share possible, system picker, pattern `tag` with sound.
    pub(crate) fn new(tag: u8) -> Self {
        Self {
            support: ShareSupport::Available,
            sources: None,
            pick: Mutex::new(FakePick::Pattern { tag, audio: true }),
            last_sink: Arc::default(),
            picked: Mutex::default(),
            requests: Arc::default(),
            broken_decoder: AtomicBool::new(false),
            slow_decoder: AtomicBool::new(false),
            bloated: false,
        }
    }

    /// Encoder whose key frames are too heavy for the server's ceiling.
    pub(crate) fn with_bloated_keyframes(mut self) -> Self {
        self.bloated = true;
        self
    }

    /// Decoders created from now on fail.
    pub(crate) fn break_decoder(&self) {
        self.broken_decoder.store(true, Ordering::Relaxed);
    }

    /// While `slow`, no decoder finishes opening.
    pub(crate) fn hold_decoders(&self, slow: bool) {
        self.slow_decoder.store(slow, Ordering::Relaxed);
    }

    /// Share impossible, for this reason.
    pub(crate) fn unavailable(support: ShareSupport) -> Self {
        Self {
            support,
            ..Self::new(0)
        }
    }

    /// Picker drawn by the client, with these sources.
    pub(crate) fn with_sources(mut self, sources: Vec<SourceOption>) -> Self {
        self.sources = Some(sources);
        self
    }

    /// Next choice.
    pub(crate) fn will_pick(&self, pick: FakePick) {
        *self.pick.lock().unwrap() = pick;
    }

    /// Requests received by `pick`.
    pub(crate) fn picked(&self) -> Vec<PickRequest> {
        self.picked.lock().unwrap().clone()
    }

    /// Capture requests received by the started sources.
    pub(crate) fn capture_requests(&self) -> Vec<CaptureRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// The last shared source stops by itself (window closed).
    pub(crate) fn end_source(&self, why: SourceEnd) {
        if let Some(sink) = self.last_sink.lock().unwrap().as_ref() {
            sink.end(why);
        }
    }
}

impl SourcePicker for FakeShareSystem {
    fn support(&self) -> ShareSupport {
        self.support
    }

    fn sources(&self) -> Option<Vec<SourceOption>> {
        self.sources.clone()
    }

    fn picture(&self, _source: SourceKey) -> SourcePicture {
        SourcePicture::Missing
    }

    fn pick(&self, request: PickRequest, done: PickDone) {
        self.picked.lock().unwrap().push(request);
        // Like the system: a key outside the list is refused.
        let listed = match (&self.sources, request) {
            (Some(sources), PickRequest::Listed(key)) => {
                sources.iter().any(|source| source.key == key)
            }
            (None, PickRequest::System(_)) => true,
            (Some(_), PickRequest::System(_)) | (None, PickRequest::Listed(_)) => false,
        };
        let result = match self.pick.lock().unwrap().clone() {
            _ if !listed => Err(PickError::Failed("source inconnue".into())),
            FakePick::Cancel => Err(PickError::Cancelled),
            FakePick::Pattern { tag, audio } => Ok(PickedShare {
                video: Box::new(Endable {
                    pattern: TestPattern::new(FrameSize::new(640, 360).unwrap(), tag),
                    last_sink: Arc::clone(&self.last_sink),
                    requests: Arc::clone(&self.requests),
                }),
                audio: Some(if audio {
                    Box::new(StereoBeep::default()) as Box<dyn ShareAudioSource>
                } else {
                    Box::new(NoShareAudio)
                }),
            }),
        };
        // Like the system picker: response from another thread.
        std::thread::spawn(move || done(result));
    }
}

impl VideoCodecs for FakeShareSystem {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        let encoder = OpenH264Encoder::default();
        if self.bloated {
            Ok(Box::new(Bloated(encoder)))
        } else {
            Ok(Box::new(encoder))
        }
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        while self.slow_decoder.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.broken_decoder.load(Ordering::Relaxed) {
            return Err(MediaError::Codec("décodeur de test en panne".into()));
        }
        Ok(Box::new(OpenH264Decoder::new()?))
    }
}

/// Bytes added to each key frame: far more than one second of the
/// highest ceiling.
const BLOAT: usize = 8 * 1024 * 1024;

/// Encoder whose key frames carry trailing zeros (allowed by
/// H.264 Annex B), to exceed any ceiling.
struct Bloated(OpenH264Encoder);

impl VideoEncoder for Bloated {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let Some(encoded) = self.0.encode(frame, wanted)? else {
            return Ok(None);
        };
        if !encoded.is_keyframe() {
            return Ok(Some(encoded));
        }
        let mut data = encoded.data().to_vec();
        data.resize(data.len() + BLOAT, 0);
        EncodedFrame::new(data, FrameKind::Key, encoded.timestamp()).map(Some)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.0.set_target(target)
    }
}

/// Pattern whose entry a test keeps, to signal its end.
struct Endable {
    pattern: TestPattern,
    last_sink: Arc<Mutex<Option<FrameSink>>>,
    requests: Arc<Mutex<Vec<CaptureRequest>>>,
}

impl ScreenSource for Endable {
    fn kind(&self) -> ShareSource {
        ShareSource::Window
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        *self.last_sink.lock().unwrap() = Some(sink.clone());
        self.requests.lock().unwrap().push(request);
        self.pattern.start(request, sink)
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(Self {
            pattern: self.pattern.clone(),
            last_sink: Arc::clone(&self.last_sink),
            requests: Arc::clone(&self.requests),
        })
    }
}
