//! VideoToolbox H.264 decoder: Annex B → NV12 ([`VideoFrame`]). The SPS and
//! PPS of a keyframe (re)describe the stream; an existing session is
//! kept if it accepts the new description. Synchronous: the decoded
//! frame is returned by the call that submitted it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use disvoice_client_core::media::{MediaError, VideoDecoder, VideoFrame};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMSampleTimingInfo, CMTime,
    CMVideoFormatDescriptionCreateFromH264ParameterSets, kCMBlockBufferAssureMemoryNowFlag,
    kCMTimeInvalid,
};
use objc2_core_video::CVImageBuffer;
use objc2_video_toolbox::{
    VTDecodeFrameFlags, VTDecodeInfoFlags, VTDecompressionOutputCallbackRecord,
    VTDecompressionSession, kVTDecompressionPropertyKey_RealTime,
    kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder,
};

use super::cf::{self, Failure};
use super::{h264, nv12, pixels};

/// Frame returned by the callback.
type Output = Result<VideoFrame, String>;

/// Session opened on a stream description.
struct Session {
    session: CFRetained<VTDecompressionSession>,
    outputs: Receiver<Output>,
    /// `Box<Sender<Output>>` read by the callback; freed after `invalidate`.
    context: *mut Sender<Output>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: live session. After waiting for the frames in progress then
        // `Invalidate`, no more callbacks: the context is freed once.
        unsafe {
            let _ = self.session.wait_for_asynchronous_frames();
            self.session.invalidate();
            drop(Box::from_raw(self.context));
        }
    }
}

/// Described stream: session, description and the SPS and PPS that produced it.
/// A single `Option` for the four: never a description without a session.
struct Stream {
    session: Session,
    format: CFRetained<CMFormatDescription>,
    sps: Vec<u8>,
    pps: Vec<u8>,
}

/// VideoToolbox decoder, opened on the first keyframe.
pub(crate) struct VtDecoder {
    stream: Option<Stream>,
}

// SAFETY: CF objects with an atomic counter, usable from any
// thread; the decoder is only called from one thread at a time (`&mut self`).
unsafe impl Send for VtDecoder {}

/// Must the stream be (re)described for these SPS and PPS? Yes with no stream in progress
/// (first one, or dropped after an error) or if they change.
pub(crate) fn needs_description(current: Option<(&[u8], &[u8])>, sps: &[u8], pps: &[u8]) -> bool {
    current != Some((sps, pps))
}

impl VtDecoder {
    pub(crate) fn new() -> Self {
        Self { stream: None }
    }

    /// New stream description, if the parameter sets change.
    /// The old stream is dropped first: on a failure, nothing is
    /// described anymore, and the next keyframe retries.
    fn describe(&mut self, sps: &[u8], pps: &[u8]) -> Result<(), Failure> {
        let current = self
            .stream
            .as_ref()
            .map(|stream| (stream.sps.as_slice(), stream.pps.as_slice()));
        if !needs_description(current, sps, pps) {
            return Ok(());
        }
        let previous = self.stream.take();
        let format = format_description(sps, pps)?;
        let accepts = |stream: &Stream| {
            // SAFETY: session and description alive during the call.
            unsafe {
                stream
                    .session
                    .session
                    .can_accept_format_description(&format)
            }
        };
        let session = match previous {
            Some(stream) if accepts(&stream) => stream.session,
            stale => {
                // The old session is closed before opening the new one.
                drop(stale);
                open(&format)?
            }
        };
        self.stream = Some(Stream {
            session,
            format,
            sps: sps.to_vec(),
            pps: pps.to_vec(),
        });
        Ok(())
    }

    /// Puts the session out of use without dropping it, as the
    /// system would (tests).
    #[cfg(test)]
    pub(crate) fn break_session(&self) {
        if let Some(stream) = &self.stream {
            // SAFETY: live session; `Invalidate` can be called again by
            // `Drop`, which then ignores the wait error.
            unsafe { stream.session.session.invalidate() };
        }
    }
}

impl VideoDecoder for VtDecoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let unit = h264::annex_b_to_avcc(data)?;
        if let (Some(sps), Some(pps)) = (unit.sps, unit.pps) {
            self.describe(sps, pps)?;
        }
        let Some(stream) = &self.stream else {
            return Err(MediaError::Codec(
                "image reçue avant la première image clé".into(),
            ));
        };
        if unit.avcc.is_empty() {
            return Ok(None);
        }
        let result = decode_on(stream, &unit.avcc);
        if result.is_err() {
            // Session possibly out of use, or unreadable data: the
            // stream resumes at the next keyframe, on a new session. Its
            // output queue goes with it: no leftover is returned later
            // for another frame.
            self.stream = None;
        }
        result
    }
}

/// Decodes an AVCC frame and waits for its output.
fn decode_on(stream: &Stream, avcc: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
    let sample = sample_buffer(avcc, &stream.format)?;
    let session = &stream.session;
    let mut info = VTDecodeInfoFlags::empty();
    // SAFETY: session and sample alive. Without asynchronous decoding,
    // the callback is called before the return; the wait that follows guarantees it.
    let status = unsafe {
        let status = session.session.decode_frame(
            &sample,
            VTDecodeFrameFlags::empty(),
            std::ptr::null_mut(),
            &mut info,
        );
        let _ = session.session.wait_for_asynchronous_frames();
        status
    };
    cf::check("VTDecompressionSessionDecodeFrame", status)?;
    // At most one output per frame; a call in error drops the session and
    // its queue (`decode`): what is there comes from this frame.
    match session.outputs.try_recv().ok() {
        Some(Ok(frame)) => Ok(Some(frame)),
        Some(Err(message)) => Err(MediaError::Codec(message)),
        None => Ok(None),
    }
}

/// Description of an H.264 stream from its SPS and its PPS.
fn format_description(sps: &[u8], pps: &[u8]) -> Result<CFRetained<CMFormatDescription>, Failure> {
    let pointers = [sps, pps].map(|set| NonNull::from(set).cast::<u8>());
    let sizes = [sps.len(), pps.len()];
    let mut out: *const CMFormatDescription = std::ptr::null();
    // SAFETY: two pointers and two sizes valid during the call;
    // `out` receives a retained description (+1).
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromH264ParameterSets(
            None,
            2,
            NonNull::from(&pointers).cast(),
            NonNull::from(&sizes).cast(),
            h264::AVCC_LENGTH_BYTES as i32,
            NonNull::from(&mut out),
        )
    };
    let pointer = NonNull::new(out.cast_mut())
        .filter(|_| status == 0)
        .ok_or(Failure {
            call: "CMVideoFormatDescriptionCreateFromH264ParameterSets",
            status,
        })?;
    // SAFETY: description returned retained (+1) by a "Create" function.
    Ok(unsafe { CFRetained::from_raw(pointer) })
}

/// Opens a decompression session that returns NV12 (`420v` or `420f`,
/// at the decoder's choice, to avoid a conversion).
fn open(format: &CMFormatDescription) -> Result<Session, Failure> {
    // SAFETY: `CFStringRef` constant exported by VideoToolbox.
    let hardware = unsafe { kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder };
    let specification: CFRetained<CFDictionary<CFString, CFType>> =
        CFDictionary::from_slices(&[hardware], &[cf::cf_bool(true)]);
    // Not `420f` alone, though it would spare the extension of a limited range:
    // the system then blends each row of chroma with a quarter of the next one,
    // up to 42 out of 255 off on a coloured edge (measured, no setting avoids it).
    let destination =
        cf::nv12_attributes(&[nv12::FORMAT_VIDEO_RANGE, nv12::FORMAT_FULL_RANGE], None);
    let (sender, outputs) = channel();
    let context = Box::into_raw(Box::new(sender));
    let record = VTDecompressionOutputCallbackRecord {
        decompressionOutputCallback: Some(decompression_output),
        decompressionOutputRefCon: context.cast(),
    };
    let mut out: *mut VTDecompressionSession = std::ptr::null_mut();
    // SAFETY: arguments alive during the call; `context` lives until the
    // session's `Drop`, after `invalidate`; `out` receives +1.
    let status = unsafe {
        VTDecompressionSession::create(
            None,
            format,
            Some(specification.as_ref()),
            Some(destination.as_ref()),
            &record,
            NonNull::from(&mut out),
        )
    };
    let Some(pointer) = NonNull::new(out).filter(|_| status == 0) else {
        // SAFETY: no session created: the context is ours alone.
        drop(unsafe { Box::from_raw(context) });
        return Err(Failure {
            call: "VTDecompressionSessionCreate",
            status,
        });
    };
    let session = Session {
        // SAFETY: session returned retained (+1) by a "Create" function.
        session: unsafe { CFRetained::from_raw(pointer) },
        outputs,
        context,
    };
    // SAFETY: live decompression session; constant key of
    // VideoToolbox, which expects a boolean.
    unsafe {
        cf::set_property(
            &session.session,
            kVTDecompressionPropertyKey_RealTime,
            cf::cf_bool(true),
        )?;
    }
    Ok(session)
}

/// CoreMedia sample of an AVCC frame (data copied).
fn sample_buffer(
    avcc: &[u8],
    format: &CMFormatDescription,
) -> Result<CFRetained<CMSampleBuffer>, Failure> {
    let len = avcc.len();
    let block = block_buffer(avcc)?;
    // SAFETY: reading a CoreMedia constant.
    let invalid: CMTime = unsafe { kCMTimeInvalid };
    let timing = CMSampleTimingInfo {
        duration: invalid,
        presentationTimeStamp: invalid,
        decodeTimeStamp: invalid,
    };
    let mut sample: *mut CMSampleBuffer = std::ptr::null_mut();
    // SAFETY: a sample, a timing entry, a size, all alive
    // during the call; `sample` receives +1.
    let status = unsafe {
        CMSampleBuffer::create_ready(
            None,
            Some(&block),
            Some(format),
            1,
            1,
            &timing,
            1,
            &len,
            NonNull::from(&mut sample),
        )
    };
    let sample = NonNull::new(sample)
        .filter(|_| status == 0)
        .ok_or(Failure {
            call: "CMSampleBufferCreateReady",
            status,
        })?;
    // SAFETY: sample returned retained (+1) by a "Create" function.
    Ok(unsafe { CFRetained::from_raw(sample) })
}

/// CoreMedia block that contains a copy of `avcc`.
fn block_buffer(avcc: &[u8]) -> Result<CFRetained<CMBlockBuffer>, Failure> {
    let len = avcc.len();
    let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
    // SAFETY: block of `len` bytes allocated by CoreMedia; `block` receives +1.
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            std::ptr::null_mut(),
            len,
            None,
            std::ptr::null(),
            0,
            len,
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        )
    };
    let block = NonNull::new(block).filter(|_| status == 0).ok_or(Failure {
        call: "CMBlockBufferCreateWithMemoryBlock",
        status,
    })?;
    // SAFETY: block returned retained (+1) by a "Create" function.
    let block = unsafe { CFRetained::from_raw(block) };
    // SAFETY: `avcc` is `len` bytes, the block too; copy only.
    let status =
        unsafe { CMBlockBuffer::replace_data_bytes(NonNull::from(avcc).cast(), &block, 0, len) };
    cf::check("CMBlockBufferReplaceDataBytes", status)?;
    Ok(block)
}

/// VideoToolbox output callback.
///
/// # Safety
///
/// Called by VideoToolbox only: `context` is the session's `Box<Sender>`
/// (freed after `invalidate`), `image` is null or lent (+0)
/// during the call.
unsafe extern "C-unwind" fn decompression_output(
    context: *mut c_void,
    _frame: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _pts: CMTime,
    _duration: CMTime,
) {
    // SAFETY: see "Safety" above.
    let sender = unsafe { &*context.cast::<Sender<Output>>() };
    if flags.contains(VTDecodeInfoFlags::FrameDropped) {
        return;
    }
    let output = match NonNull::new(image) {
        // SAFETY: non-null image, lent during the call; copied immediately.
        Some(image) if status == 0 => pixels::read_frame(unsafe { image.as_ref() }, Duration::ZERO)
            .map_err(|error| error.to_string()),
        _ => Err(format!("décodage : statut {status}")),
    };
    let _ = sender.send(output);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_is_described_again_unless_nothing_changed() {
        let (sps, pps) = ([0x67, 0x42].as_slice(), [0x68].as_slice());
        // First stream, or stream dropped after an error.
        assert!(needs_description(None, sps, pps));
        assert!(!needs_description(Some((sps, pps)), sps, pps));
        assert!(needs_description(Some((sps, pps)), &[0x67, 0x4d], pps));
        assert!(needs_description(Some((sps, pps)), sps, &[0x68, 0x01]));
    }
}
