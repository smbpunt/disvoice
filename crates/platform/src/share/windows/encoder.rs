//! Media Foundation H.264 encoder ([`VideoEncoder`]): in-memory NV12 frames
//! → Annex B, SPS and PPS before each IDR, no B-frames, Constrained
//! Baseline profile. Hardware first, software ("H264 Encoder MFT"
//! from Microsoft) otherwise; a hardware encoder that fails along the way
//! gives way to software, with a keyframe.
//!
//! The MFT lives in its own COM thread ([`Worker`]): each trait call sends it
//! a copy of the frame (cost of one NV12 copy per frame, not
//! measured) and waits for the answer. The MFT is only created at the first frame
//! (it needs the size) and recreated only if the size changes, if it
//! fails (at the next call, with a keyframe) or if it ignores a
//! keyframe request; the bitrate and frame rate change on the fly.

mod mft;
mod session;

use std::time::Duration;

use disvoice_client_core::media::{
    EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, VideoEncoder, VideoFrame,
};

use self::session::{Pending, Session};
use super::com::Worker;
use super::h264::ParameterSets;
use super::keyframes::{KeyVerdict, KeyWatch, Outbox};
use super::mfplat::Mfplat;

#[cfg(test)]
pub(super) use self::mft::software_encoder_present;

/// Maximum wait for an answer from the open encoder.
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Maximum wait when the encoder must be (re)opened during the call:
/// enumeration and activation of the hardware MFTs included.
const OPEN_WAIT: Duration = Duration::from_secs(15);

/// Encoded frames kept waiting to be returned (one per call).
const MAX_PENDING: usize = 4;

/// Starting bitrate, before the pipeline's first `set_target`.
const INITIAL_TARGET: EncoderTarget = EncoderTarget {
    bitrate_kbps: 4_000,
    max_bitrate_kbps: 6_000,
    frame_rate: 30,
};

/// Encoders tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EncoderChoice {
    /// Hardware first, software otherwise.
    HardwareFirst,
    /// Software only (tests without a graphics card).
    SoftwareOnly,
}

enum Request {
    Encode(VideoFrame, FrameKind),
    Target(EncoderTarget),
}

type Reply = Result<Option<EncodedFrame>, MediaError>;

/// Media Foundation H.264 encoder.
pub(super) struct MfEncoder {
    worker: Worker<Request, Reply>,
    /// Size of the last frame encoded without error: another size,
    /// or an error, reopens the encoder ([`OPEN_WAIT`] wait).
    open_size: Option<FrameSize>,
}

impl MfEncoder {
    /// Starts the encoder thread (COM and Media Foundation); the MFT
    /// is chosen at the first frame.
    pub(super) fn new(choice: EncoderChoice) -> Result<Self, MediaError> {
        let worker = Worker::spawn(
            "encodeur H.264",
            move |api| Ok(EncoderState::new(api, choice)),
            |state: &mut EncoderState, request| match request {
                Request::Encode(frame, wanted) => state.encode(&frame, wanted),
                Request::Target(target) => state.set_target(target).map(|()| None),
            },
        )?;
        Ok(Self {
            worker,
            open_size: None,
        })
    }
}

impl VideoEncoder for MfEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let wait = if self.open_size == Some(frame.size()) {
            CALL_WAIT
        } else {
            OPEN_WAIT
        };
        let reply = self
            .worker
            .call(Request::Encode(frame.clone(), wanted), wait)
            .and_then(|reply| reply);
        self.open_size = reply.is_ok().then_some(frame.size());
        reply
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.worker
            .call(Request::Target(target), CALL_WAIT)?
            .map(drop)
    }
}

/// State of the encoder thread.
struct EncoderState {
    api: Mfplat,
    choice: EncoderChoice,
    target: EncoderTarget,
    session: Option<Session>,
    params: ParameterSets,
    pending: Pending,
    watch: KeyWatch,
}

impl EncoderState {
    fn new(api: Mfplat, choice: EncoderChoice) -> Self {
        Self {
            api,
            choice,
            target: INITIAL_TARGET,
            session: None,
            params: ParameterSets::default(),
            pending: Outbox::new(MAX_PENDING),
            watch: KeyWatch::default(),
        }
    }

    /// Session ready for this size; `true` if it was just
    /// opened (first frame: keyframe).
    fn ready_session(&mut self, frame: &VideoFrame) -> Result<bool, MediaError> {
        let usable = self
            .session
            .as_ref()
            .is_some_and(|session| session.size() == frame.size());
        if usable {
            return Ok(false);
        }
        self.session = None;
        self.params = ParameterSets::default();
        self.pending.clear();
        // Type negotiated at the frame rate requested at opening; later
        // rates go through the bitrate correction ([`Rates`]).
        let session = Session::open(self.api, self.choice, frame.size(), self.target)?;
        tracing::info!(
            encoder = session.name(),
            hardware = session.is_hardware(),
            "H.264 encoder opened"
        );
        self.session = Some(session);
        Ok(true)
    }

    fn encode(&mut self, frame: &VideoFrame, wanted: FrameKind) -> Reply {
        let opened = self.ready_session(frame)?;
        let key = opened || wanted == FrameKind::Key || self.pending.take_key_request();
        if key {
            self.watch.requested();
        }
        let keys_before = self.pending.keys();
        let result = match self.session.as_mut() {
            Some(session) => session.encode(frame, key, &mut self.params, &mut self.pending),
            None => Err(MediaError::Codec("encodeur absent".into())),
        };
        if let Err(error) = result {
            return self.recover(frame, error);
        }
        if self.pending.keys() > keys_before {
            self.watch.key_seen();
        }
        if self.watch.frame_given() == KeyVerdict::Overdue {
            // The encoder ignores the request: reopened at the next frame, which
            // gives an IDR.
            tracing::warn!("requested keyframe never returned: encoder reopened");
            self.session = None;
        }
        Ok(self.pending.pop())
    }

    /// After an error: the encoder is closed (reopened at the next call,
    /// with a keyframe); a hardware encoder gives way to
    /// software, tried at once.
    fn recover(&mut self, frame: &VideoFrame, error: MediaError) -> Reply {
        let hardware = self.session.as_ref().is_some_and(Session::is_hardware);
        self.session = None;
        if !hardware || self.choice == EncoderChoice::SoftwareOnly {
            return Err(error);
        }
        tracing::warn!("hardware encoder failed ({error}): software encoder");
        self.choice = EncoderChoice::SoftwareOnly;
        self.encode(frame, FrameKind::Key)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.target = target;
        if let Some(session) = self.session.as_mut() {
            session.retarget(target);
        }
        Ok(())
    }
}
