//! An encoder MFT in the middle of streaming: frames given, outputs read and
//! reshaped (Annex B, SPS and PPS before each IDR).
//!
//! Synchronous MFT (software): `ProcessInput` then `ProcessOutput` until
//! "no more input". Asynchronous MFT (hardware): it requests its inputs
//! (`METransformNeedInput`) and announces its outputs (`METransformHaveOutput`)
//! through events, read here without waiting; a frame that arrives without a
//! request is lost (the encoder is behind), and the output of a frame
//! is awaited at most the duration of one frame.

use std::time::{Duration, Instant};

use disvoice_client_core::media::{EncodedFrame, EncoderTarget, FrameSize, MediaError, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncVideoForceKeyFrame, IMFMediaEventGenerator, IMFSample, IMFShutdown,
    METransformHaveOutput, METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE, MF_E_NOTACCEPTING,
    MF_EVENT_FLAG_NO_WAIT, MF_MT_MPEG_SEQUENCE_HEADER,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::Interface as _;

use super::super::com::failed;
use super::super::h264::{self, ParameterSets, StreamError};
use super::super::keyframes::Outbox;
use super::super::mf::{
    MAX_OUTPUTS_PER_DRAIN, Output, blob, memory_sample, process_output, sample_bytes,
    set_codec_value,
};
use super::super::mfplat::Mfplat;
use super::super::rates::Rates;
use super::super::ticks::{frame_ticks, from_ticks, to_ticks};
use super::EncoderChoice;
use super::mft::{self, Mft};

/// Queue of ready encoded frames.
pub(super) type Pending = Outbox<EncodedFrame>;

/// Pause between two reads of an asynchronous MFT's events.
const EVENT_POLL: Duration = Duration::from_millis(1);

/// Seconds without any output from an asynchronous MFT before declaring it
/// failed (hardware encoder silently refusing in-memory
/// frames): the pipeline then switches to software.
const SILENT_SECONDS: u32 = 2;

/// Events of an asynchronous MFT, counted since the last call.
#[derive(Default)]
struct Events {
    need_input: u32,
    have_output: u32,
}

/// Encoder MFT opened for a size.
pub(super) struct Session {
    api: Mfplat,
    mft: Mft,
    events: Option<IMFMediaEventGenerator>,
    size: FrameSize,
    /// Frame rate of the type negotiated at opening.
    nominal_rate: u32,
    /// Current frame rate requested by the pipeline.
    frame_rate: u32,
    need_input: u32,
    /// Frames given to an asynchronous MFT without any output
    /// coming: beyond [`SILENT_SECONDS`], it is declared failed.
    silent_frames: u32,
}

impl Session {
    pub(super) fn open(
        api: Mfplat,
        choice: EncoderChoice,
        size: FrameSize,
        target: EncoderTarget,
    ) -> Result<Self, MediaError> {
        let mft = mft::open(api, choice, size, target)?;
        let events = if mft.asynchronous {
            Some(
                mft.transform
                    .cast::<IMFMediaEventGenerator>()
                    .map_err(failed("IMFMediaEventGenerator"))?,
            )
        } else {
            None
        };
        Ok(Self {
            api,
            mft,
            events,
            size,
            nominal_rate: target.frame_rate.max(1),
            frame_rate: target.frame_rate.max(1),
            need_input: 0,
            silent_frames: 0,
        })
    }

    pub(super) fn size(&self) -> FrameSize {
        self.size
    }

    pub(super) fn name(&self) -> &str {
        &self.mft.name
    }

    pub(super) fn is_hardware(&self) -> bool {
        self.mft.hardware
    }

    /// New bitrate and new frame rate, on the fly: the negotiated type keeps
    /// the opening frame rate (changing it would force a keyframe), the
    /// given bitrate is corrected by the ratio of the rates ([`Rates`]).
    pub(super) fn retarget(&mut self, target: EncoderTarget) {
        self.frame_rate = target.frame_rate.max(1);
        if let Some(codec) = &self.mft.codec
            && !mft::apply_rates(codec, Rates::for_target(target, self.nominal_rate))
        {
            tracing::debug!("new bitrate refused by the encoder");
        }
    }

    /// Requests a keyframe; `false` if the encoder did not accept it
    /// (no `ICodecAPI`, or refusal).
    fn force_keyframe(&self) -> bool {
        self.mft.codec.as_ref().is_some_and(|codec| {
            set_codec_value(
                codec,
                &CODECAPI_AVEncVideoForceKeyFrame,
                VARIANT::from(1u32),
            )
        })
    }

    /// Gives a frame; the ready encoded frames go into `pending`.
    pub(super) fn encode(
        &mut self,
        frame: &VideoFrame,
        key: bool,
        params: &mut ParameterSets,
        pending: &mut Pending,
    ) -> Result<(), MediaError> {
        let duration = frame_ticks(self.frame_rate);
        let sample = memory_sample(
            self.api,
            frame.data(),
            to_ticks(frame.timestamp()),
            duration,
        )?;
        if key && !self.force_keyframe() {
            tracing::debug!("keyframe request refused by {}", self.mft.name);
        }
        if self.events.is_some() {
            return self.encode_async(&sample, params, pending);
        }
        // SAFETY: complete sample, synchronous MFT streaming, in
        // the thread that owns it.
        match unsafe { self.mft.transform.ProcessInput(0, &sample, 0) } {
            Err(error) if error.code() == MF_E_NOTACCEPTING => {
                // Outputs are waiting to be read: read them, then
                // give the frame again once.
                self.drain(params, pending)?;
                // SAFETY: same.
                unsafe { self.mft.transform.ProcessInput(0, &sample, 0) }
                    .map_err(failed("ProcessInput"))?;
            }
            other => other.map_err(failed("ProcessInput"))?,
        }
        self.drain(params, pending)
    }

    fn encode_async(
        &mut self,
        sample: &IMFSample,
        params: &mut ParameterSets,
        pending: &mut Pending,
    ) -> Result<(), MediaError> {
        let before = pending.accepted();
        self.poll(params, pending)?;
        if self.need_input == 0 {
            tracing::trace!("hardware encoder behind: frame lost");
        } else {
            self.need_input -= 1;
            // SAFETY: the MFT requested an input; complete sample.
            unsafe { self.mft.transform.ProcessInput(0, sample, 0) }
                .map_err(failed("ProcessInput"))?;
            let deadline = Instant::now() + from_ticks(frame_ticks(self.frame_rate));
            while pending.accepted() == before && Instant::now() < deadline {
                std::thread::sleep(EVENT_POLL);
                self.poll(params, pending)?;
            }
        }
        if pending.accepted() > before {
            self.silent_frames = 0;
        } else {
            self.silent_frames += 1;
        }
        if self.silent_frames > self.frame_rate.saturating_mul(SILENT_SECONDS) {
            return Err(MediaError::Codec(format!(
                "encodeur {} muet depuis {SILENT_SECONDS} s",
                self.mft.name
            )));
        }
        Ok(())
    }

    /// Reads the pending events without waiting, and the announced
    /// outputs.
    fn poll(
        &mut self,
        params: &mut ParameterSets,
        pending: &mut Pending,
    ) -> Result<(), MediaError> {
        let events = self.read_events()?;
        self.need_input += events.need_input;
        for _ in 0..events.have_output {
            // A type change is followed by a new read: two
            // attempts at most, to never loop forever.
            for _ in 0..2 {
                match process_output(self.api, &self.mft.transform)? {
                    Output::Sample(sample) => {
                        self.push(&sample, params, pending)?;
                        break;
                    }
                    Output::StreamChange => self.renegotiate()?,
                    Output::NeedMoreInput => break,
                }
            }
        }
        Ok(())
    }

    fn read_events(&self) -> Result<Events, MediaError> {
        let mut events = Events::default();
        let Some(generator) = &self.events else {
            return Ok(events);
        };
        loop {
            // SAFETY: non-blocking read on the generator of a live
            // MFT, in the thread that owns it.
            match unsafe { generator.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => {
                    // SAFETY: type of a live event.
                    let kind = unsafe { event.GetType() }.unwrap_or(0);
                    if kind == METransformNeedInput.0 as u32 {
                        events.need_input += 1;
                    } else if kind == METransformHaveOutput.0 as u32 {
                        events.have_output += 1;
                    }
                }
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(events),
                Err(error) => return Err(failed("GetEvent")(error)),
            }
        }
    }

    /// Synchronous MFT: reads the ready outputs, [`MAX_OUTPUTS_PER_DRAIN`]
    /// at most.
    fn drain(
        &mut self,
        params: &mut ParameterSets,
        pending: &mut Pending,
    ) -> Result<(), MediaError> {
        for _ in 0..MAX_OUTPUTS_PER_DRAIN {
            match process_output(self.api, &self.mft.transform)? {
                Output::NeedMoreInput => return Ok(()),
                Output::StreamChange => self.renegotiate()?,
                Output::Sample(sample) => self.push(&sample, params, pending)?,
            }
        }
        Err(MediaError::Codec(format!(
            "encodeur {} : sorties sans fin",
            self.mft.name
        )))
    }

    /// The MFT changed its output type: take the one it offers.
    fn renegotiate(&mut self) -> Result<(), MediaError> {
        // SAFETY: type offered by the MFT, returned as is.
        unsafe {
            let proposed = self
                .mft
                .transform
                .GetOutputAvailableType(0, 0)
                .map_err(failed("GetOutputAvailableType"))?;
            self.mft
                .transform
                .SetOutputType(0, &proposed, 0)
                .map_err(failed("SetOutputType"))
        }
    }

    /// Puts an output back in shape and stores it in `pending`.
    fn push(
        &self,
        sample: &IMFSample,
        params: &mut ParameterSets,
        pending: &mut Pending,
    ) -> Result<(), MediaError> {
        let (data, time) = sample_bytes(sample)?;
        let shaped = match h264::access_unit(&data, params) {
            Err(StreamError::MissingParameterSets) => {
                // SPS and PPS only in the sequence header of the type.
                // SAFETY: reading the MFT's current output type.
                let current = unsafe { self.mft.transform.GetOutputCurrentType(0) }
                    .map_err(failed("GetOutputCurrentType"))?;
                if let Some(header) = blob(&current, &MF_MT_MPEG_SEQUENCE_HEADER) {
                    params.remember(&header);
                }
                h264::access_unit(&data, params)
            }
            other => other,
        };
        let (bytes, kind) = shaped.map_err(|error| MediaError::Codec(error.to_string()))?;
        let frame = EncodedFrame::new(bytes, kind, from_ticks(time))?;
        let is_key = frame.is_keyframe();
        pending.push(frame, is_key);
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: no more MFT calls after this; an asynchronous MFT is
        // shut down (`IMFShutdown`), then the activation object frees its
        // resources, as Media Foundation requires.
        unsafe {
            if self.events.is_some()
                && let Ok(shutdown) = self.mft.transform.cast::<IMFShutdown>()
            {
                let _ = shutdown.Shutdown();
            }
            let _ = self.mft.activate.ShutdownObject();
        }
    }
}
