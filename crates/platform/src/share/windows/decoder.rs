//! Media Foundation H.264 decoder ([`VideoDecoder`]): Annex B → in-memory
//! NV12, cropped to the SPS size (the decoder returns aligned buffers,
//! 1088 rows for 1080p).
//!
//! The MFT (Microsoft's "H264 Video Decoder MFT", synchronous, low
//! latency, no graphics card) lives in its own COM thread ([`Worker`]).
//! It is created at the first SPS received, and recreated if the size changes. Before
//! the first keyframe, each frame is refused with an error: the
//! pipeline then asks for a keyframe again.

pub(crate) mod output;

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoDecoder, VideoFrame};
use disvoice_protocol::h264::Sps;
use windows::Win32::Media::MediaFoundation::{
    CLSID_MSH264DecoderMFT, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFTransform, MF_E_NOTACCEPTING,
    MF_LOW_LATENCY, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFVideoFormat_H264,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::core::Interface as _;

use self::output::OutputLayout;
use super::com::{Worker, failed};
use super::h264::first_sps;
use super::mf::{
    MAX_OUTPUTS_PER_DRAIN, Output, memory_sample, process_output, set_codec_value, video_type,
};
use super::mfplat::Mfplat;
use super::ticks::frame_ticks;

/// Maximum wait for a decoder answer.
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Maximum wait when the frame carries an SPS: the decoder may be
/// (re)created during the call.
const OPEN_WAIT: Duration = Duration::from_secs(10);

/// Frame rate announced to the decoder (no effect on decoding).
const NOMINAL_RATE: u32 = 30;

type Reply = Result<Option<VideoFrame>, MediaError>;

/// Media Foundation H.264 decoder.
pub(super) struct MfDecoder {
    worker: Worker<Vec<u8>, Reply>,
}

impl MfDecoder {
    /// Starts the decoder thread (COM and Media Foundation); the MFT is
    /// created at the first SPS.
    pub(super) fn new() -> Result<Self, MediaError> {
        let worker = Worker::spawn(
            "décodeur H.264",
            |api| Ok(DecoderState { api, session: None }),
            |state: &mut DecoderState, data: Vec<u8>| state.decode(&data),
        )?;
        Ok(Self { worker })
    }
}

impl VideoDecoder for MfDecoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let wait = if first_sps(data).is_some() {
            OPEN_WAIT
        } else {
            CALL_WAIT
        };
        self.worker.call(data.to_vec(), wait)?
    }
}

struct DecoderState {
    api: Mfplat,
    session: Option<DecodeSession>,
}

impl DecoderState {
    fn decode(&mut self, data: &[u8]) -> Reply {
        if let Some(sps) = first_sps(data) {
            let sps = Sps::read(sps).ok_or_else(|| MediaError::Codec("unreadable SPS".into()))?;
            let (width, height) = sps.shown;
            let size = FrameSize::new(width, height)?;
            if self
                .session
                .as_ref()
                .is_none_or(|session| session.size != size)
            {
                self.session = None;
                self.session = Some(DecodeSession::open(self.api, size)?);
            }
        }
        let Some(session) = self.session.as_mut() else {
            return Err(MediaError::Codec("en attente d'une image clé".into()));
        };
        let decoded = session.decode(data);
        if decoded.is_err() {
            // MFT in error: recreated at the next keyframe (the pipeline asks
            // for one again on this error).
            self.session = None;
        }
        decoded
    }
}

/// Decoder MFT opened for a size.
struct DecodeSession {
    api: Mfplat,
    transform: IMFTransform,
    size: FrameSize,
    layout: OutputLayout,
    /// Number of the next frame (internal timestamp of the MFT).
    index: i64,
}

impl DecodeSession {
    fn open(api: Mfplat, size: FrameSize) -> Result<Self, MediaError> {
        // SAFETY: MFT created, set up and used in this thread (multithreaded
        // apartment of the `Worker`); complete media types.
        let transform = unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).map_err(
                    |error| MediaError::Unavailable(format!("décodeur H.264 : {error}")),
                )?;
            if let Ok(attributes) = transform.GetAttributes() {
                let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            if let Ok(codec) = transform.cast::<ICodecAPI>() {
                set_codec_value(&codec, &CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            }
            let input = video_type(api, &MFVideoFormat_H264, size, NOMINAL_RATE)?;
            transform
                .SetInputType(0, &input, 0)
                .map_err(failed("SetInputType (H.264)"))?;
            transform
        };
        let layout = OutputLayout::negotiate(&transform, size)?;
        // SAFETY: MFT set up, start of the stream.
        unsafe {
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .and_then(|()| transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0))
                .map_err(failed("début du flux"))?;
        }
        Ok(Self {
            api,
            transform,
            size,
            layout,
            index: 0,
        })
    }

    /// Gives a frame; returns the last decoded frame ready.
    fn decode(&mut self, data: &[u8]) -> Reply {
        let duration = frame_ticks(NOMINAL_RATE);
        let sample = memory_sample(self.api, data, self.index * duration, duration)?;
        self.index += 1;
        let mut latest = None;
        // SAFETY: complete sample, MFT streaming, in its thread.
        match unsafe { self.transform.ProcessInput(0, &sample, 0) } {
            Err(error) if error.code() == MF_E_NOTACCEPTING => {
                // Outputs are waiting: read them, then give the
                // frame again once.
                self.drain(&mut latest)?;
                // SAFETY: same.
                unsafe { self.transform.ProcessInput(0, &sample, 0) }
                    .map_err(failed("ProcessInput"))?;
            }
            other => other.map_err(failed("ProcessInput"))?,
        }
        self.drain(&mut latest)?;
        Ok(latest)
    }

    /// Reads the ready outputs ([`MAX_OUTPUTS_PER_DRAIN`] at most); keeps
    /// the most recent.
    fn drain(&mut self, latest: &mut Option<VideoFrame>) -> Result<(), MediaError> {
        for _ in 0..MAX_OUTPUTS_PER_DRAIN {
            match process_output(self.api, &self.transform)? {
                Output::NeedMoreInput => return Ok(()),
                Output::StreamChange => {
                    self.layout = OutputLayout::negotiate(&self.transform, self.size)?;
                }
                Output::Sample(sample) => {
                    let start = (ColorRange::Limited, Duration::ZERO);
                    *latest = Some(self.layout.read(&sample, self.size, start)?);
                }
            }
        }
        Err(MediaError::Codec(
            "le décodeur ne cesse de rendre des sorties".into(),
        ))
    }
}
