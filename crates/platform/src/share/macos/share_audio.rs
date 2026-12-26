//! Share sound (F122), through ScreenCaptureKit: the screen's sound without
//! Disvoice's (`excludesCurrentProcessAudio`), or the sound of only the
//! application of the chosen window (picker filter). 48 kHz stereo
//! as `f32`, written into the [`ShareAudioSink`].
//!
//! A separate stream, on the same selection as the image: the sound starts and
//! stops independently of the image, as the traits require. Its
//! image (tiny, two per second) is ignored.
//!
//! Our callback does not allocate and takes no lock: buffer list on
//! the stack, exclusive access without waiting ([`Exclusive`]), fixed
//! conversion buffer. Before calling it, `screencapturekit` takes an
//! `RwLock` for reading and allocates (copy of the callback list): this is
//! acceptable because this callback arrives on a system dispatch queue,
//! not on a real-time audio thread. Real time is on the playback side,
//! in the [`ShareAudioSink`].
//!
//! Format: the stream asks for 48 kHz stereo as `f32`. Any other format
//! (known only at the first sample, hence not at startup) is
//! logged once and ignored: the share continues without sound.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;

use disvoice_client_core::media::{MediaError, ShareAudioSink, ShareAudioSource};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescriptionGetStreamBasicDescription, CMBlockBuffer,
    CMSampleBuffer as RawSampleBuffer,
};
use screencapturekit::prelude::*;

use super::capture::{self, Running, Selection};
use super::exclusive::Exclusive;
use super::stereo::{self, Format};

/// Stereo frames converted per pass (buffer on the stack).
const CHUNK_FRAMES: usize = 512;

/// Frame size of the sound stream, which is not read.
const IGNORED_SIDE: u32 = 64;

/// Rate requested for the sound stream's frame, which is not read: the
/// lowest; [`capture::frame_interval`] lets two per second through.
const IGNORED_RATE: u32 = 1;

/// Share sound source. Dropping the source stops its stream.
pub(crate) struct MacShareAudio {
    selection: Arc<Selection>,
    stream: Option<Running>,
}

impl MacShareAudio {
    pub(crate) fn new(selection: Arc<Selection>) -> Self {
        Self {
            selection,
            stream: None,
        }
    }
}

impl ShareAudioSource for MacShareAudio {
    fn again(&self) -> Box<dyn ShareAudioSource> {
        Box::new(Self::new(Arc::clone(&self.selection)))
    }

    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError> {
        // One stream at a time: the old one stops before the new one.
        self.stream = None;
        let config = SCStreamConfiguration::new()
            .with_width(IGNORED_SIDE)
            .with_height(IGNORED_SIDE)
            .with_minimum_frame_interval(&capture::frame_interval(IGNORED_RATE))
            .with_captures_audio(true)
            .with_excludes_current_process_audio(true)
            .with_sample_rate(stereo::SAMPLE_RATE as i32)
            .with_channel_count(2);
        let writer = Exclusive::new(Writer {
            sink,
            scratch: [0.0; CHUNK_FRAMES * 2],
            refused: false,
        });
        let outputs = move |stream: &mut SCStream| {
            stream.add_output_handler(
                move |sample: CMSampleBuffer, _| {
                    writer.try_with(|writer| writer.write(&sample));
                },
                SCStreamOutputType::Audio,
            )?;
            // Without an image output, ScreenCaptureKit complains on every frame.
            stream.add_output_handler(|_: CMSampleBuffer, _| {}, SCStreamOutputType::Screen)?;
            Ok(())
        };
        // The source's stop is signalled through the image stream.
        let running = Running::start(&self.selection, &config, "sound", outputs, |_| {})?;
        self.stream = Some(running);
        Ok(())
    }
}

/// Buffer list on the stack, large enough for [`stereo::MAX_CHANNELS`]
/// separate channels (`AudioBufferList` declares a single buffer, the following
/// ones come after it in memory).
#[repr(C)]
struct BufferList {
    list: AudioBufferList,
    more: [AudioBuffer; stereo::MAX_CHANNELS as usize - 1],
}

impl BufferList {
    fn empty() -> Self {
        let empty = AudioBuffer {
            mNumberChannels: 0,
            mDataByteSize: 0,
            mData: std::ptr::null_mut(),
        };
        Self {
            list: AudioBufferList {
                mNumberBuffers: 0,
                mBuffers: [empty],
            },
            more: [empty; stereo::MAX_CHANNELS as usize - 1],
        }
    }

    /// Fills the list with the sample's buffers; returns the block
    /// that carries the data (retained), to keep while they are read.
    fn fill(&mut self, sample: &RawSampleBuffer) -> Option<CFRetained<CMBlockBuffer>> {
        // Pointer taken from the whole structure, not just the first field:
        // CoreMedia also writes into `more`.
        let list = std::ptr::from_mut(self).cast::<AudioBufferList>();
        let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
        // SAFETY: `list` points to `size_of::<Self>()` writable bytes,
        // on the stack, laid out like an `AudioBufferList` of
        // `MAX_CHANNELS` buffers (`repr(C)`); `block` receives a
        // retained block (+1). The two `None`s designate the default allocator,
        // which CoreMedia only uses if it must make contiguous
        // data that is not; otherwise it retains the existing block.
        let status = unsafe {
            sample.audio_buffer_list_with_retained_block_buffer(
                std::ptr::null_mut(),
                list,
                size_of::<Self>(),
                None,
                None,
                0,
                &mut block,
            )
        };
        // SAFETY: block returned retained (+1) by the call above, released by
        // `CFRetained` (without allocation: the sample retains it too).
        let block = NonNull::new(block).map(|block| unsafe { CFRetained::from_raw(block) });
        block.filter(|_| status == 0)
    }
}

/// What the sound callback owns.
struct Writer {
    sink: ShareAudioSink,
    scratch: [f32; CHUNK_FRAMES * 2],
    /// A refused format has already been logged.
    refused: bool,
}

impl Writer {
    /// Copies a sound sample into the share buffer.
    fn write(&mut self, sample: &CMSampleBuffer) {
        let raw = sample.as_ptr().cast::<RawSampleBuffer>();
        // SAFETY: the sample is retained by `sample` for the whole call.
        let Some(raw) = (unsafe { raw.as_ref() }) else {
            return;
        };
        let Some(format) = format_of(raw) else {
            return;
        };
        let Some(layout) = stereo::layout(format) else {
            if !self.refused {
                // Only once: the share continues without sound (F122).
                self.refused = true;
                tracing::warn!("share sound ignored, unsupported format: {format:?}");
            }
            return;
        };
        let mut list = BufferList::empty();
        // Kept until the end: the buffers of `list` point into it.
        let Some(_block) = list.fill(raw) else {
            return;
        };
        let count = (list.list.mNumberBuffers as usize).min(stereo::MAX_CHANNELS as usize);
        let entries = std::iter::once(&list.list.mBuffers[0]).chain(list.more.iter());
        let mut buffers: [&[f32]; 2] = [&[], &[]];
        for (slot, entry) in buffers.iter_mut().zip(entries.take(count.min(2))) {
            *slot = samples(entry);
        }
        let used = &buffers[..count.min(2)];
        let mut start = 0;
        loop {
            let written = stereo::fill_stereo(layout, used, start, &mut self.scratch);
            if written == 0 {
                break;
            }
            self.sink.write(&self.scratch[..written * 2]);
            start += written;
        }
    }
}

/// Sound format of a sample; `None` if it describes none.
fn format_of(sample: &RawSampleBuffer) -> Option<Format> {
    // SAFETY: read on a live sample; the returned description is
    // retained (atomic counter, no allocation).
    let format = unsafe { sample.format_description() }?;
    // SAFETY: live description (retained above); the returned pointer is
    // null (not sound) or valid as long as `format` lives, here the whole
    // function.
    let description =
        unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref() }?;
    Some(Format {
        sample_rate: description.mSampleRate,
        format_id: description.mFormatID,
        flags: description.mFormatFlags,
        bits_per_channel: description.mBitsPerChannel,
        channels: description.mChannelsPerFrame,
    })
}

/// `f32` samples of a buffer; empty if it is null or misaligned.
fn samples(buffer: &AudioBuffer) -> &[f32] {
    let data = buffer.mData.cast::<f32>().cast_const();
    let aligned = !data.is_null() && data.cast::<c_void>().align_offset(align_of::<f32>()) == 0;
    if !aligned {
        return &[];
    }
    let len = buffer.mDataByteSize as usize / size_of::<f32>();
    // SAFETY: `mData` points to `mDataByteSize` bytes of the block retained by
    // the caller for the whole duration of use, aligned for `f32`.
    unsafe { std::slice::from_raw_parts(data, len) }
}
