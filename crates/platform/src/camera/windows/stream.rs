//! Stream of a camera: its source, and the reader of Media Foundation that
//! calls back at each image (`Receiver`). The thread that owns the camera never
//! waits inside the system, and can always turn it off.

use std::sync::mpsc::{self, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::{
    IMFMediaEvent, IMFMediaSource, IMFSample, IMFSourceReader, IMFSourceReaderCallback,
    IMFSourceReaderCallback_Impl, MF_LOW_LATENCY, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_ASYNC_CALLBACK, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM,
};
use windows::core::HRESULT;

use super::failure::{Failed, at};
use super::library::Session;
use crate::share::windows::mfplat::{MediaFoundation, Mfplat};

/// The stream read, as its reader calls it.
pub(super) const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Time Media Foundation has to let go of a reader released.
const LET_GO: Duration = Duration::from_secs(5);

/// What the thread of a camera waits for.
pub(super) enum Event {
    Answer(Answer),
    /// Nobody wants the camera any more.
    Stop,
}

/// Answer of the reader to a request: an image, or why there is none.
pub(super) struct Answer {
    pub(super) status: HRESULT,
    pub(super) flags: u32,
    /// Time of the sample.
    pub(super) time: i64,
    sample: Option<Carried>,
    /// Read before `clock`: see `captured_at`.
    pub(super) now: Instant,
    /// Time of the system.
    pub(super) clock: i64,
}

impl Answer {
    pub(super) fn sample(&self) -> Option<&IMFSample> {
        self.sample.as_ref().map(|Carried(sample)| sample)
    }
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
    /// Lives as long as the reader: see [`Quiet`].
    _alive: Sender<Never>,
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

/// Nothing is ever sent: only the end of the channel matters.
enum Never {}

/// End of the reader. Released, it may still be at work on the threads of Media
/// Foundation, which must not be stopped, nor its libraries unloaded, before it
/// is gone: its callback goes with it. Without this wait, the tests of this
/// folder end in an access violation.
struct Quiet(mpsc::Receiver<Never>);

impl Drop for Quiet {
    fn drop(&mut self) {
        if std::env::var("NO_WAIT").is_ok_and(|value| !value.is_empty()) {
            return;
        }
        if matches!(self.0.recv_timeout(LET_GO), Err(RecvTimeoutError::Timeout)) {
            tracing::warn!("camera: reader still at work, Media Foundation is left running");
            std::mem::forget(MediaFoundation::start());
        }
    }
}

/// Source of a camera and its reader. Dropped, the camera is off, then the
/// reader is gone: the order of the fields.
pub(super) struct Stream {
    _lit: Lit,
    reader: IMFSourceReader,
    _quiet: Quiet,
}

impl Stream {
    /// Reader of the first video stream of `source`, not started.
    pub(super) fn open(
        session: &Session,
        source: IMFMediaSource,
        events: Sender<Event>,
    ) -> Result<Self, Failed> {
        let lit = Lit(source);
        let (alive, gone) = channel();
        let api = session.api();
        let callback: IMFSourceReaderCallback = Receiver {
            events,
            api,
            _alive: alive,
        }
        .into();
        let attributes = api.create_attributes(3)?;
        // SAFETY: attributes and values of the types expected.
        unsafe {
            attributes
                .SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)
                .and_then(|()| {
                    attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)
                })
                .and_then(|()| attributes.SetUINT32(&MF_LOW_LATENCY, 1))
                .map_err(at("attributes of the reader"))?;
        }
        let reader = session.reader(&lit.0, &attributes).map_err(at("reader"))?;
        let stream = Self {
            _lit: lit,
            reader,
            _quiet: Quiet(gone),
        };
        // A camera may have other streams (photo, microphone).
        // SAFETY: live reader, not started.
        unsafe {
            let all = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
            stream
                .reader
                .SetStreamSelection(all, false)
                .and_then(|()| stream.reader.SetStreamSelection(STREAM, true))
                .map_err(at("stream"))?;
        }
        Ok(stream)
    }

    pub(super) fn reader(&self) -> &IMFSourceReader {
        &self.reader
    }

    /// Asks for the next image, given as an [`Event`]. The first one turns the
    /// camera on.
    pub(super) fn ask(&self) -> Result<(), Failed> {
        // SAFETY: live reader, in asynchronous mode: no output is given.
        unsafe { self.reader.ReadSample(STREAM, 0, None, None, None, None) }.map_err(at("start"))
    }
}
