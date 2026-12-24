//! VideoToolbox H.264 encoder: Constrained Baseline profile (`42e01f` on the
//! SDP side), no B-frames, real time, normal bitrate regulation (T20: low
//! latency regulation drops frames beyond the target bitrate).
//! Keyframe only on request. AVCC output converted to Annex B, SPS
//! and PPS before each IDR.
//!
//! Synchronous: each frame is awaited (`CompleteFrames`) before returning
//! control, which keeps the output order equal to the input order.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, VideoEncoder,
    VideoFrame,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMSampleBuffer, kCMTimeInvalid, kCMVideoCodecType_H264};
use objc2_core_video::{CVPixelBuffer, CVPixelBufferPool};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, kVTCompressionPropertyKey_AllowFrameReordering,
    kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_DataRateLimits,
    kVTCompressionPropertyKey_ExpectedFrameRate, kVTCompressionPropertyKey_MaxKeyFrameInterval,
    kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_RealTime, kVTEncodeFrameOptionKey_ForceKeyFrame,
    kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel,
    kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder,
};

use super::cf::{self, Failure};
use super::{encoded, nv12, pixels};

/// What the output callback returns for a frame.
pub enum Output {
    /// Encoded frame, in Annex B.
    Frame { data: Vec<u8>, keyframe: bool, pts: Duration },
    /// Frame skipped by bitrate regulation.
    Dropped,
    /// Encoder or conversion error.
    Failed(String),
}

/// T165: knobs of the prototype.
#[derive(Debug, Clone, Copy)]
pub struct Tuning {
    pub real_time: bool,
    /// `PrioritizeEncodingSpeedOverQuality`.
    pub speed: bool,
    pub hardware: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { real_time: true, speed: false, hardware: true }
    }
}

/// Session opened for a given size and range.
struct Session {
    session: CFRetained<VTCompressionSession>,
    size: FrameSize,
    range: ColorRange,
    outputs: Receiver<Output>,
    /// `Box<Sender<Output>>` read by the callback; freed after `invalidate`.
    context: *mut Sender<Output>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: live session. `CompleteFrames` returns all frames in
        // progress, then `Invalidate` guarantees that no callback follows: the
        // context can then be freed, once.
        unsafe {
            let _ = self.session.complete_frames(kCMTimeInvalid);
            self.session.invalidate();
            drop(Box::from_raw(self.context));
        }
    }
}

/// VideoToolbox encoder, opened on the first frame and reopened when the
/// size or range changes.
pub struct VtEncoder {
    /// T165: outputs go there instead, and nobody waits for them.
    outside: Option<Sender<Output>>,
    tuning: Tuning,
    session: Option<Session>,
    target: EncoderTarget,
    /// Last instant passed to the encoder, which wants them increasing.
    last_pts: Option<Duration>,
}

// SAFETY: the VideoToolbox session is a CF object with an atomic counter,
// usable from any thread; the encoder is only called from one
// thread at a time (`&mut self`). The context (`Sender`) is `Send`.
unsafe impl Send for VtEncoder {}

impl VtEncoder {
    /// T165: encoder that never waits; its outputs arrive in `outputs`, in
    /// order, from a thread of the system.
    pub fn pipelined(outputs: Sender<Output>, tuning: Tuning) -> Self {
        Self { outside: Some(outputs), tuning, ..Self::new() }
    }

    /// T165: today's encoder with other knobs.
    pub fn tuned(tuning: Tuning) -> Self {
        Self { tuning, ..Self::new() }
    }

    /// T165: submits without waiting.
    pub fn submit(&mut self, frame: &VideoFrame, wanted: FrameKind) -> Result<(), MediaError> {
        let pts = next_pts(self.last_pts, frame.timestamp());
        self.last_pts = Some(pts);
        let session = self.session_for(frame)?;
        let buffer = pool_buffer(&session.session)?;
        pixels::write_frame(frame, &buffer)?;
        send(&session.session, &buffer, pts, wanted == FrameKind::Key)?;
        Ok(())
    }

    pub(crate) fn new() -> Self {
        Self {
            outside: None,
            tuning: Tuning::default(),
            session: None,
            target: EncoderTarget {
                bitrate_kbps: 4_000,
                max_bitrate_kbps: 6_000,
                frame_rate: 30,
            },
            last_pts: None,
        }
    }

    /// Session for this frame, opened or reopened as needed.
    fn session_for(&mut self, frame: &VideoFrame) -> Result<&Session, Failure> {
        let session = match self.session.take() {
            Some(current) if current.size == frame.size() && current.range == frame.range() => {
                current
            }
            stale => {
                // The old session is closed before opening the new one.
                drop(stale);
                let session = open(frame.size(), frame.range(), self.tuning, self.outside.clone())?;
                apply_target(&session.session, self.target)?;
                session
            }
        };
        Ok(self.session.insert(session))
    }

    /// Encodes a frame on the wanted session.
    fn encode_at(
        &mut self,
        frame: &VideoFrame,
        pts: Duration,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let session = self.session_for(frame)?;
        let buffer = pool_buffer(&session.session)?;
        pixels::write_frame(frame, &buffer)?;
        submit(&session.session, &buffer, pts, wanted == FrameKind::Key)?;
        // One output per submitted frame, already returned by `CompleteFrames`. A
        // call in error drops the session and its queue (`encode`): what is
        // there comes from this frame.
        match session.outputs.try_recv().ok() {
            Some(Output::Frame { data, keyframe, .. }) => {
                let kind = if keyframe {
                    FrameKind::Key
                } else {
                    FrameKind::Delta
                };
                EncodedFrame::new(data, kind, frame.timestamp()).map(Some)
            }
            Some(Output::Dropped) | None => Ok(None),
            Some(Output::Failed(message)) => Err(MediaError::Codec(message)),
        }
    }

    /// Puts the session out of use without dropping it, as the
    /// system would (tests).
    #[cfg(test)]
    pub(crate) fn break_session(&self) {
        if let Some(session) = &self.session {
            // SAFETY: live session; `Invalidate` can be called again by
            // `Drop`, which then ignores the error of `CompleteFrames`.
            unsafe { session.session.invalidate() };
        }
    }
}

impl VideoEncoder for VtEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let pts = next_pts(self.last_pts, frame.timestamp());
        self.last_pts = Some(pts);
        let result = self.encode_at(frame, pts, wanted);
        if result.is_err() {
            // Session possibly out of use (`kVTInvalidSessionErr`…): the
            // next one is reopened and restarts on a keyframe. Its queue of
            // outputs goes with it: no leftover of a call in error can
            // be returned for a later frame.
            self.session = None;
        }
        result
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.target = target;
        if let Some(session) = &self.session {
            apply_target(&session.session, target)?;
        }
        Ok(())
    }
}

/// Instant to give the encoder: the frame's, or one microsecond
/// after the previous one if it does not increase (VideoToolbox wants them increasing).
pub(crate) fn next_pts(last: Option<Duration>, timestamp: Duration) -> Duration {
    match last {
        Some(last) if timestamp <= last => last + Duration::from_micros(1),
        _ => timestamp,
    }
}

/// Does the H.264 encoder open on this machine? (tests)
#[cfg(test)]
pub(crate) fn probe(size: FrameSize) -> Result<(), Failure> {
    open(size, ColorRange::Full, Tuning::default(), None).map(drop)
}

/// Opens a compression session.
fn open(size: FrameSize, range: ColorRange, tuning: Tuning, outside: Option<Sender<Output>>) -> Result<Session, Failure> {
    // SAFETY: `CFStringRef` constant exported by VideoToolbox.
    let hardware = unsafe { kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder };
    // Hardware preferred, software accepted (virtual machine).
    let specification: CFRetained<CFDictionary<CFString, CFType>> =
        CFDictionary::from_slices(&[hardware], &[cf::cf_bool(tuning.hardware)]);
    let source = cf::nv12_attributes(&[nv12::format_of(range)], Some(size));
    let (sender, outputs) = channel();
    let context = Box::into_raw(Box::new(outside.unwrap_or(sender)));
    let mut out: *mut VTCompressionSession = std::ptr::null_mut();
    // SAFETY: valid CF dictionaries; `context` lives until the session's `Drop`,
    // after `invalidate`; `out` receives a retained session (+1).
    let status = unsafe {
        VTCompressionSession::create(
            None,
            size.width() as i32,
            size.height() as i32,
            kCMVideoCodecType_H264,
            Some(specification.as_ref()),
            Some(source.as_ref()),
            None,
            Some(compression_output),
            context.cast(),
            NonNull::from(&mut out),
        )
    };
    let Some(pointer) = NonNull::new(out).filter(|_| status == 0) else {
        // SAFETY: no session was created: the context is ours alone.
        drop(unsafe { Box::from_raw(context) });
        return Err(Failure {
            call: "VTCompressionSessionCreate",
            status,
        });
    };
    let session = Session {
        // SAFETY: session returned retained (+1) by a "Create" function.
        session: unsafe { CFRetained::from_raw(pointer) },
        size,
        range,
        outputs,
        context,
    };
    configure(&session.session, tuning)?;
    Ok(session)
}

/// Fixed settings: real time, no reordering, Constrained Baseline.
fn configure(session: &VTCompressionSession, tuning: Tuning) -> Result<(), Failure> {
    let target: &CFType = session;
    // SAFETY: the whole block works on a live compression session:
    // the keys are VideoToolbox `CFStringRef` constants, each
    // value has the type its key expects (boolean, profile string, number),
    // and `PrepareToEncodeFrames` only needs a valid session.
    unsafe {
        cf::set_property(
            target,
            kVTCompressionPropertyKey_RealTime,
            cf::cf_bool(tuning.real_time),
        )?;
        if tuning.speed {
            cf::set_property(
                target,
                objc2_video_toolbox::kVTCompressionPropertyKey_PrioritizeEncodingSpeedOverQuality,
                cf::cf_bool(true),
            )?;
        }
        cf::set_property(
            target,
            kVTCompressionPropertyKey_AllowFrameReordering,
            cf::cf_bool(false),
        )?;
        // Constrained Baseline profile (42e0): the level, for its part, follows the size
        // (4.0 or more at 1080p) whereas the SDP announces 42e01f (3.1). Fixing
        // 3.1 would cap at 720p; the decoders (VideoToolbox, Media
        // Foundation) do not refuse a level higher than announced.
        cf::set_property(
            target,
            kVTCompressionPropertyKey_ProfileLevel,
            kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel,
        )?;
        // No periodic keyframe: the pipeline requests them when a
        // viewer needs one. Zero ("no limit") is not enough:
        // VideoToolbox then puts one 30 frames after each keyframe.
        let frames = CFNumber::new_i32(i32::MAX);
        let seconds = CFNumber::new_f64(1.0e9);
        cf::set_property(
            target,
            kVTCompressionPropertyKey_MaxKeyFrameInterval,
            &frames,
        )?;
        cf::set_property(
            target,
            kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
            &seconds,
        )?;
        cf::check("PrepareToEncodeFrames", session.prepare_to_encode_frames())
    }
}

/// Average bitrate, peak bitrate over one second and expected rate.
fn apply_target(session: &VTCompressionSession, target: EncoderTarget) -> Result<(), Failure> {
    let average = CFNumber::new_i64(i64::from(target.bitrate_kbps) * 1_000);
    let peak_bytes = CFNumber::new_i64(i64::from(target.max_bitrate_kbps) * 1_000 / 8);
    let one_second = CFNumber::new_f64(1.0);
    let limits = CFArray::<CFType>::from_objects(&[&*peak_bytes as &CFType, &*one_second]);
    let rate = CFNumber::new_i64(i64::from(target.frame_rate));
    let session: &CFType = session;
    // SAFETY: live compression session; constant keys of
    // VideoToolbox; numbers for the bitrates and the rate, array
    // [bytes, seconds] for `DataRateLimits`.
    unsafe {
        cf::set_property(session, kVTCompressionPropertyKey_AverageBitRate, &average)?;
        cf::set_property(session, kVTCompressionPropertyKey_DataRateLimits, &limits)?;
        cf::set_property(session, kVTCompressionPropertyKey_ExpectedFrameRate, &rate)
    }
}

/// Source buffer taken from the session's pool (no extra copy).
fn pool_buffer(session: &VTCompressionSession) -> Result<CFRetained<CVPixelBuffer>, Failure> {
    // SAFETY: live session; the returned pool is retained.
    let pool = unsafe { session.pixel_buffer_pool() }.ok_or(Failure {
        call: "VTCompressionSessionGetPixelBufferPool",
        status: -1,
    })?;
    let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
    // SAFETY: live pool; `out` receives a retained buffer (+1).
    let status =
        unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut out)) };
    let pointer = NonNull::new(out).filter(|_| status == 0).ok_or(Failure {
        call: "CVPixelBufferPoolCreatePixelBuffer",
        status,
    })?;
    // SAFETY: buffer returned retained (+1) by a "Create" function.
    Ok(unsafe { CFRetained::from_raw(pointer) })
}

/// Submits a frame and waits for its output.
fn submit(
    session: &VTCompressionSession,
    buffer: &CVPixelBuffer,
    pts: Duration,
    keyframe: bool,
) -> Result<(), Failure> {
    send(session, buffer, pts, keyframe)?;
    // SAFETY: live session; returns when the frame is out.
    let status = unsafe { session.complete_frames(cf::cm_time(pts)) };
    cf::check("VTCompressionSessionCompleteFrames", status)
}

/// Submits a frame.
fn send(
    session: &VTCompressionSession,
    buffer: &CVPixelBuffer,
    pts: Duration,
    keyframe: bool,
) -> Result<(), Failure> {
    let options: Option<CFRetained<CFDictionary<CFString, CFType>>> = keyframe.then(|| {
        // SAFETY: `CFStringRef` constant exported by VideoToolbox.
        let key = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
        CFDictionary::from_slices(&[key], &[cf::cf_bool(true)])
    });
    let time = cf::cm_time(pts);
    let mut flags = VTEncodeInfoFlags::empty();
    // SAFETY: session, buffer and options alive during the call;
    // the encoder retains the buffer if it keeps it. No per-frame
    // reference (`source_frame_refcon` null).
    let status = unsafe {
        session.encode_frame(
            buffer,
            time,
            kCMTimeInvalid,
            options.as_deref().map(AsRef::as_ref),
            std::ptr::null_mut(),
            &mut flags,
        )
    };
    cf::check("VTCompressionSessionEncodeFrame", status)
}

/// VideoToolbox output callback.
///
/// # Safety
///
/// Called by VideoToolbox only: `context` is the session's `Box<Sender>`
/// (freed after `invalidate`), `sample` is null or lent (+0)
/// during the call.
unsafe extern "C-unwind" fn compression_output(
    context: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    // SAFETY: see "Safety" above.
    let sender = unsafe { &*context.cast::<Sender<Output>>() };
    let output = if status != 0 {
        Output::Failed(format!("encodage : statut {status}"))
    } else if flags.contains(VTEncodeInfoFlags::FrameDropped) || sample.is_null() {
        Output::Dropped
    } else {
        // SAFETY: non-null buffer, lent during the call.
        match encoded::to_annex_b(unsafe { &*sample }) {
            Ok((data, keyframe)) => {
                // SAFETY: same buffer.
                let time = unsafe { (*sample).presentation_time_stamp() };
                let nanos = cf::nanos(time.value, time.timescale, true).unwrap_or(0);
                Output::Frame { data, keyframe, pts: Duration::from_nanos(nanos as u64) }
            }
            Err(error) => Output::Failed(error.to_string()),
        }
    };
    let _ = sender.send(output);
}
