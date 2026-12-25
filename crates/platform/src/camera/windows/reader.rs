//! Camera open: a source reader of Media Foundation, which decodes and
//! converts to NV12. It calls back at each image (`Receiver`): the thread that
//! owns the camera never waits inside the system, and can always turn it off.

use std::sync::mpsc::Sender;
use std::time::Instant;

use disvoice_client_core::media::{CaptureRequest, FrameSize, MediaError, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    IMFMediaEvent, IMFMediaSource, IMFMediaType, IMFSample, IMFSourceReader,
    IMFSourceReaderCallback, IMFSourceReaderCallback_Impl, IMFSourceReaderEx, MF_LOW_LATENCY,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_ASYNC_CALLBACK, MF_SOURCE_READER_CURRENT_TYPE_INDEX,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED, MFMediaType_Video,
    MFSampleExtension_DeviceTimestamp, MFVideoFormat_NV12,
};
use windows::core::{GUID, HRESULT, Interface as _};

use super::dates::Dates;
use super::failure::{Failed, at};
use super::formats::{CHAIN, Coding, Tags, coding, cost, is_rgb};
use super::library::Session;
use crate::camera::format::{Format, choose};
use crate::camera::instant::{Film, captured_at};
use crate::camera::matrix::to_bt709;
use crate::share::windows::decoder::output::OutputLayout;
use crate::share::windows::mfplat::Mfplat;
use crate::share::windows::ticks::unpack;

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// What the thread of a camera waits for.
pub(super) enum Event {
    Answer(Answer),
    /// Nobody wants the camera any more.
    Stop,
}

/// Answer of the reader to a request: an image, or why there is none.
pub(super) struct Answer {
    status: HRESULT,
    flags: u32,
    /// Time of the sample.
    time: i64,
    sample: Option<Carried>,
    /// Read before `clock`: see `captured_at`.
    now: Instant,
    /// Time of the system.
    clock: i64,
}

/// Sample on its way to the thread of the camera.
struct Carried(IMFSample);

// SAFETY: the samples of Media Foundation may be used from any thread, one at
// a time, and both threads are in the multithreaded apartment.
unsafe impl Send for Carried {}

/// Called by the reader from the threads of Media Foundation.
#[windows_core::implement(IMFSourceReaderCallback)]
struct Receiver {
    events: Sender<Event>,
    api: Mfplat,
}

impl IMFSourceReaderCallback_Impl for Receiver_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _stream: u32,
        flags: u32,
        time: i64,
        sample: windows_core::Ref<IMFSample>,
    ) -> windows_core::Result<()> {
        let now = Instant::now();
        let answer = Answer {
            status,
            flags,
            time,
            sample: sample.cloned().map(Carried),
            now,
            clock: self.api.system_time(),
        };
        // Released in the meantime: the sample is freed here.
        let _ = self.events.send(Event::Answer(answer));
        Ok(())
    }

    fn OnFlush(&self, _stream: u32) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnEvent(
        &self,
        _stream: u32,
        _event: windows_core::Ref<IMFMediaEvent>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
}

/// Source of the images; off once dropped, whatever still refers to it.
struct Lit(IMFMediaSource);

impl Drop for Lit {
    fn drop(&mut self) {
        // SAFETY: live source; releases the device without waiting for the
        // last reference.
        if let Err(error) = unsafe { self.0.Shutdown() } {
            tracing::debug!("camera: shutdown: {error}");
        }
    }
}

/// Format announced by the camera.
struct Native {
    media_type: IMFMediaType,
    format: Format,
    subtype: u32,
    tags: Tags,
    /// Are its pixels as wide as they are high?
    is_square: bool,
}

impl Native {
    /// `None` for a size the chain cannot carry.
    fn read(media_type: IMFMediaType) -> Option<Self> {
        let (images, seconds) = pair(&media_type, &MF_MT_FRAME_RATE).unwrap_or((0, 1));
        let format = Format {
            size: size_of_type(&media_type)?,
            max_rate: f64::from(images) / f64::from(seconds.max(1)),
        };
        let (wide, high) = pair(&media_type, &MF_MT_PIXEL_ASPECT_RATIO).unwrap_or((1, 1));
        // SAFETY: reads an attribute of a live type.
        let subtype = unsafe { media_type.GetGUID(&MF_MT_SUBTYPE) }.ok()?;
        Some(Self {
            format,
            subtype: subtype.data1,
            tags: tags(&media_type),
            is_square: wide == high,
            media_type,
        })
    }

    /// Formats of the camera, the cheapest to read first; those that would
    /// give a distorted picture only if it has no other.
    fn all(reader: &IMFSourceReader) -> Vec<Self> {
        // SAFETY: reads the types of a live reader, until the last one.
        let types =
            (0..).map_while(|index| unsafe { reader.GetNativeMediaType(STREAM, index) }.ok());
        let mut natives: Vec<_> = types.filter_map(Self::read).collect();
        if natives.iter().any(|native| native.is_square) {
            natives.retain(|native| native.is_square);
        }
        natives.sort_by_key(|native| cost(native.subtype));
        natives
    }
}

/// What the reader gives.
struct Output {
    layout: OutputLayout,
    size: FrameSize,
    coding: Coding,
}

impl Output {
    fn read(reader: &IMFSourceReader, native: &Native) -> Result<Self, Failed> {
        // SAFETY: reads the type of a live reader.
        let current = unsafe { reader.GetCurrentMediaType(STREAM) }.map_err(at("output"))?;
        let given = size_of_type(&current).ok_or(MediaError::InvalidFrame("camera image"))?;
        // A decoder works on blocks of 16 rows: 1088 for 1080.
        let filmed = native.format.size;
        let fits = filmed.width() <= given.width() && filmed.height() <= given.height();
        let size = if fits { filmed } else { given };
        Ok(Self {
            layout: OutputLayout::of(&current, size),
            size,
            coding: coding(tags(&current), native.tags, native.subtype),
        })
    }
}

/// Camera that films, until dropped.
pub(super) struct Camera {
    // First: off before anything else is released.
    _lit: Lit,
    reader: IMFSourceReader,
    output: Output,
    dates: Dates,
    film: Film,
}

impl Camera {
    /// Films with `source`, whose images are told to `events`: the first one
    /// is asked for, unless `is_given_up`.
    pub(super) fn open(
        session: &Session,
        source: IMFMediaSource,
        request: CaptureRequest,
        events: Sender<Event>,
        is_given_up: impl Fn() -> bool,
    ) -> Result<Self, Failed> {
        let lit = Lit(source);
        let reader = reader(session, &lit.0, events)?;
        let output = configure(session, &reader, request)?;
        let camera = Self {
            _lit: lit,
            reader,
            output,
            dates: Dates::from(session.api().system_time()),
            film: Film::new(request.frame_rate),
        };
        // Not turned on at all.
        if is_given_up() {
            return Err(MediaError::Stopped.into());
        }
        camera.ask()?;
        Ok(camera)
    }

    /// Asks for the next image, given as an [`Event`]. The first one turns the
    /// camera on.
    fn ask(&self) -> Result<(), Failed> {
        // SAFETY: live reader, in asynchronous mode: no output is given.
        unsafe { self.reader.ReadSample(STREAM, 0, None, None, None, None) }.map_err(at("start"))
    }

    /// Reads an answer of the reader, and asks for the next one. No image if
    /// this one is to be left out; an error if the camera stopped.
    pub(super) fn take(&mut self, answer: Answer) -> Result<Option<(VideoFrame, Instant)>, Failed> {
        let has = |flag: i32| answer.flags & flag as u32 != 0;
        answer.status.ok().map_err(at("images"))?;
        if has(MF_SOURCE_READERF_ERROR.0) || has(MF_SOURCE_READERF_ENDOFSTREAM.0) {
            let ended = "the camera stopped by itself";
            return Err(MediaError::Unavailable(ended.into()).into());
        }
        if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0)
            || has(MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0)
        {
            self.output = changed(&self.reader)?;
        }
        let image = self.read(&answer);
        self.ask()?;
        Ok(image)
    }

    /// Copies an image, and says when it was captured (F486). `None` without
    /// one, or for one to leave out: too close to the previous one,
    /// unreadable, or whose instant cannot be told.
    fn read(&mut self, answer: &Answer) -> Option<(VideoFrame, Instant)> {
        let Carried(sample) = answer.sample.as_ref()?;
        // SAFETY: reads an attribute of a live sample.
        let driver = unsafe { sample.GetUINT64(&MFSampleExtension_DeviceTimestamp) }.ok();
        let date = self.dates.date(driver, answer.time, answer.clock);
        let captured = captured_at(answer.now, i128::from(answer.clock) * 100, date)?;
        let timestamp = self.film.keep(date)?;
        let Coding { is_bt601, range } = self.output.coding;
        let size = self.output.size;
        let frame = self.output.layout.read(sample, size, (range, timestamp));
        let frame = match frame {
            Ok(frame) if is_bt601 => to_bt709(&frame),
            read => read,
        };
        let frame = frame.inspect_err(|error| tracing::debug!("unreadable camera image: {error}"));
        Some((frame.ok()?, captured))
    }
}

/// Reader of the first video stream of `source`.
fn reader(
    session: &Session,
    source: &IMFMediaSource,
    events: Sender<Event>,
) -> Result<IMFSourceReader, Failed> {
    let api = session.api();
    let callback: IMFSourceReaderCallback = Receiver { events, api }.into();
    let attributes = api.create_attributes(3)?;
    // SAFETY: attributes and values of the types expected, then calls on the
    // live reader. A camera may have other streams (photo, microphone).
    unsafe {
        attributes
            .SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)
            .and_then(|()| {
                attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)
            })
            .and_then(|()| attributes.SetUINT32(&MF_LOW_LATENCY, 1))
            .map_err(at("attributes of the reader"))?;
        let reader = session.reader(source, &attributes).map_err(at("reader"))?;
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .and_then(|()| reader.SetStreamSelection(STREAM, true))
            .map_err(at("stream"))?;
        Ok(reader)
    }
}

/// Sets the format of the camera that suits `request`, and an output in NV12.
/// A format the system cannot convert leaves its place to the next one.
fn configure(
    session: &Session,
    reader: &IMFSourceReader,
    request: CaptureRequest,
) -> Result<Output, Failed> {
    let mut natives = Native::all(reader);
    let mut refused = None;
    loop {
        let formats: Vec<_> = natives.iter().map(|native| native.format).collect();
        let Some(position) = choose(&formats, request) else {
            let none = || MediaError::Unavailable("no usable format".into()).into();
            return Err(refused.unwrap_or_else(none));
        };
        let native = natives.remove(position);
        match set(session, reader, &native) {
            Ok(output) => return Ok(output),
            Err(failed) => {
                tracing::debug!("camera: format {:?} refused", native.format);
                refused.get_or_insert(failed);
            }
        }
    }
}

fn set(session: &Session, reader: &IMFSourceReader, native: &Native) -> Result<Output, Failed> {
    let wanted = session.api().create_media_type()?;
    // SAFETY: live reader; `native` is one of its own types, and `wanted` a
    // new one, given attributes of the types expected.
    unsafe {
        let extended = reader.cast::<IMFSourceReaderEx>().map_err(at("reader"))?;
        extended
            .SetNativeMediaType(STREAM, &native.media_type)
            .map_err(at("format"))?;
        wanted
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .and_then(|()| wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12))
            .map_err(at("conversion"))?;
        // Left to itself, the converter codes RGB in BT.601 or in BT.709
        // depending on the size, and does not say which.
        if is_rgb(native.subtype) {
            wanted
                .SetUINT32(&MF_MT_YUV_MATRIX, CHAIN.matrix)
                .and_then(|()| wanted.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, CHAIN.range))
                .map_err(at("conversion"))?;
        }
        reader
            .SetCurrentMediaType(STREAM, None, &wanted)
            .map_err(at("conversion"))?;
    }
    Output::read(reader, native)
}

/// Output of a camera that changed its format by itself.
fn changed(reader: &IMFSourceReader) -> Result<Output, Failed> {
    let index = MF_SOURCE_READER_CURRENT_TYPE_INDEX.0 as u32;
    // SAFETY: reads a type of a live reader.
    let native = unsafe { reader.GetNativeMediaType(STREAM, index) }.map_err(at("new format"))?;
    let native = Native::read(native).ok_or(MediaError::InvalidFrame("camera image"))?;
    Output::read(reader, &native)
}

/// Pair of numbers stored in an attribute.
fn pair(media_type: &IMFMediaType, key: &GUID) -> Option<(u32, u32)> {
    // SAFETY: reads an attribute of a live type.
    unsafe { media_type.GetUINT64(key) }.ok().map(unpack)
}

fn size_of_type(media_type: &IMFMediaType) -> Option<FrameSize> {
    let (width, height) = pair(media_type, &MF_MT_FRAME_SIZE)?;
    FrameSize::new(width, height).ok()
}

fn tags(media_type: &IMFMediaType) -> Tags {
    // SAFETY: reads an attribute of a live type; absent, it counts as unknown.
    let read = |key: &GUID| unsafe { media_type.GetUINT32(key) }.unwrap_or(0);
    Tags {
        matrix: read(&MF_MT_YUV_MATRIX),
        range: read(&MF_MT_VIDEO_NOMINAL_RANGE),
    }
}
