//! Camera made up for the tests: a media source of Media Foundation, read by
//! the same code as a real one, without any device.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    IMFAsyncCallback, IMFAsyncResult, IMFMediaEvent, IMFMediaEventGenerator_Impl,
    IMFMediaEventQueue, IMFMediaSource, IMFMediaSource_Impl, IMFMediaStream, IMFMediaStream_Impl,
    IMFMediaType, IMFPresentationDescriptor, IMFStreamDescriptor,
    MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS, MEError, MEMediaSample, MENewStream, MESourceStarted,
    MEStreamStarted, MF_E_SHUTDOWN, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MFMEDIASOURCE_IS_LIVE, MFMediaType_Video,
    MFSampleExtension_DeviceTimestamp, MFSampleExtension_Token, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{GUID, HRESULT, IUnknown, Interface as _, PCSTR, Result, s, w};
use windows_core::Ref;

use super::super::capture::Device;
use super::super::failure::Failed;
use super::super::library::Session;
use crate::share::windows::mf::memory_sample;
use crate::share::windows::mfplat::{Mfplat, load, owned, symbol};
use crate::share::windows::ticks::pack;

/// Time between two images.
const PACE: Duration = Duration::from_millis(40);

/// How long before being handed over each image says it was captured, in 100 ns.
pub(super) const AGE: i64 = 300_000;

/// Format of the camera, and the image it gives in it.
#[derive(Clone)]
pub(super) struct Shown {
    pub(super) subtype: GUID,
    pub(super) size: (u32, u32),
    /// Images per second.
    pub(super) rate: u32,
    /// `MF_MT_YUV_MATRIX` and `MF_MT_VIDEO_NOMINAL_RANGE`, 0 for unsaid.
    pub(super) tags: (u32, u32),
    /// `MF_MT_DEFAULT_STRIDE`; negative for a picture given from the bottom.
    pub(super) stride: Option<i32>,
    pub(super) data: Vec<u8>,
}

/// How the camera behaves after its first images.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Behaviour {
    /// Films until it is released.
    Films,
    /// Refuses to start, with this error.
    Refuses(HRESULT),
    /// Fails with this error after three images.
    Fails(HRESULT),
    /// Says nothing more after three images, and leaves the list.
    Vanishes,
    /// Starts, and never gives an image.
    Mute,
}

/// What the tests see of the camera.
#[derive(Default)]
pub(super) struct Watch {
    pub(super) opened: AtomicU32,
    pub(super) images: AtomicU32,
    pub(super) released: AtomicU32,
}

/// Camera to open.
#[derive(Clone)]
pub(super) struct FakeDevice {
    pub(super) formats: Arc<Vec<Shown>>,
    pub(super) behaviour: Behaviour,
    /// Do its samples carry the date of a driver?
    pub(super) has_driver_dates: bool,
    pub(super) watch: Arc<Watch>,
}

impl Device for FakeDevice {
    fn open(&self, session: &Session) -> std::result::Result<IMFMediaSource, Failed> {
        self.watch.opened.fetch_add(1, SeqCst);
        source(session.api(), self.clone()).map_err(super::super::failure::at("made-up camera"))
    }

    fn is_present(&self, _session: &Session) -> bool {
        self.behaviour != Behaviour::Vanishes
    }
}

type NewQueue = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type NewStream =
    unsafe extern "system" fn(u32, u32, *const *mut c_void, *mut *mut c_void) -> HRESULT;
type NewPresentation =
    unsafe extern "system" fn(u32, *const *mut c_void, *mut *mut c_void) -> HRESULT;

/// Function of `mfplat.dll`, not imported either by the tests.
///
/// # Safety
///
/// As for [`symbol`].
unsafe fn function<F: Copy>(name: PCSTR) -> F {
    let module = load(w!("mfplat.dll")).unwrap();
    // SAFETY: guaranteed by the caller.
    unsafe { symbol(module, name) }.unwrap()
}

fn new_queue() -> Result<IMFMediaEventQueue> {
    let mut raw = null_mut();
    // SAFETY: signature of `MFCreateEventQueue`; local output.
    unsafe {
        let create: NewQueue = function(s!("MFCreateEventQueue"));
        owned(create(&mut raw), raw)
    }
}

fn media_type(api: Mfplat, shown: &Shown) -> Result<IMFMediaType> {
    let media_type = api.create_media_type().unwrap();
    // SAFETY: new type, given attributes of the types expected.
    unsafe {
        media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media_type.SetGUID(&MF_MT_SUBTYPE, &shown.subtype)?;
        media_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(shown.size.0, shown.size.1))?;
        media_type.SetUINT64(&MF_MT_FRAME_RATE, pack(shown.rate, 1))?;
        media_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        media_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        if let Some(stride) = shown.stride {
            media_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, stride as u32)?;
        }
        let (matrix, range) = shown.tags;
        for (key, value) in [
            (&MF_MT_YUV_MATRIX, matrix),
            (&MF_MT_VIDEO_NOMINAL_RANGE, range),
        ] {
            if value != 0 {
                media_type.SetUINT32(key, value)?;
            }
        }
    }
    Ok(media_type)
}

fn source(api: Mfplat, device: FakeDevice) -> Result<IMFMediaSource> {
    let types = device.formats.iter().map(|shown| media_type(api, shown));
    let types: Vec<_> = types.collect::<Result<_>>()?;
    let raws: Vec<_> = types.iter().map(|media_type| media_type.as_raw()).collect();
    let mut raw = null_mut();
    // SAFETY: signature of `MFCreateStreamDescriptor`; `raws` are live types,
    // retained by the descriptor.
    let descriptor: IMFStreamDescriptor = unsafe {
        let create: NewStream = function(s!("MFCreateStreamDescriptor"));
        owned(create(0, raws.len() as u32, raws.as_ptr(), &mut raw), raw)?
    };
    let mut raw = null_mut();
    // SAFETY: signature of `MFCreatePresentationDescriptor`; same.
    let presentation: IMFPresentationDescriptor = unsafe {
        let create: NewPresentation = function(s!("MFCreatePresentationDescriptor"));
        let presentation: IMFPresentationDescriptor =
            owned(create(1, &descriptor.as_raw(), &mut raw), raw)?;
        presentation.SelectStream(0)?;
        descriptor
            .GetMediaTypeHandler()?
            .SetCurrentMediaType(&types[0])?;
        presentation
    };
    let shared = Arc::new(Shared {
        api,
        device,
        queue: new_queue()?,
        source: Mutex::new(None),
        descriptor,
    });
    let source: IMFMediaSource = FakeSource {
        queue: new_queue()?,
        presentation,
        stream: FakeStream(Arc::clone(&shared)).into(),
        shared: Arc::clone(&shared),
    }
    .into();
    *shared.source.lock().unwrap() = Some(source.clone());
    Ok(source)
}

/// What the source and its stream have in common.
struct Shared {
    api: Mfplat,
    device: FakeDevice,
    /// Events of the stream.
    queue: IMFMediaEventQueue,
    descriptor: IMFStreamDescriptor,
    /// Until the end of the source, which it keeps alive.
    source: Mutex<Option<IMFMediaSource>>,
}

// SAFETY: the objects of Media Foundation may be called from any thread; the
// rest is behind a lock or atomic.
unsafe impl Send for Shared {}
// SAFETY: same.
unsafe impl Sync for Shared {}

impl Shared {
    fn source(&self) -> Result<IMFMediaSource> {
        let source = self.source.lock().unwrap_or_else(PoisonError::into_inner);
        source.clone().ok_or_else(|| MF_E_SHUTDOWN.into())
    }

    /// Image of the format the reader asked for.
    fn shown(&self) -> Result<&Shown> {
        // SAFETY: reads of a live descriptor.
        let (size, subtype) = unsafe {
            let current = self
                .descriptor
                .GetMediaTypeHandler()?
                .GetCurrentMediaType()?;
            (
                current.GetUINT64(&MF_MT_FRAME_SIZE)?,
                current.GetGUID(&MF_MT_SUBTYPE)?,
            )
        };
        let formats = self.device.formats.iter();
        let mut same = formats
            .filter(|shown| pack(shown.size.0, shown.size.1) == size && shown.subtype == subtype);
        Ok(same.next().unwrap())
    }

    fn give(&self, token: Option<&IUnknown>) -> Result<()> {
        std::thread::sleep(PACE);
        let count = self.device.watch.images.fetch_add(1, SeqCst);
        let behaviour = self.device.behaviour;
        match behaviour {
            Behaviour::Mute => return Ok(()),
            Behaviour::Vanishes if count >= 3 => return Ok(()),
            Behaviour::Fails(error) if count >= 3 => {
                // SAFETY: live queue; the event has no value.
                return unsafe {
                    let empty = PROPVARIANT::default();
                    let kind = MEError.0 as u32;
                    self.queue
                        .QueueEventParamVar(kind, &GUID::zeroed(), error, &empty)
                };
            }
            _ => {}
        }
        let filmed = self.api.system_time() - AGE;
        let time = i64::from(count) * PACE.as_nanos() as i64 / 100;
        let sample = memory_sample(self.api, &self.shown()?.data, time, 400_000).unwrap();
        // SAFETY: new sample, given attributes of the types expected, then
        // retained by the queue.
        unsafe {
            if self.device.has_driver_dates {
                sample.SetUINT64(&MFSampleExtension_DeviceTimestamp, filmed as u64)?;
            }
            if let Some(token) = token {
                sample.SetUnknown(&MFSampleExtension_Token, token)?;
            }
            let kind = MEMediaSample.0 as u32;
            self.queue
                .QueueEventParamUnk(kind, &GUID::zeroed(), HRESULT(0), &sample)
        }
    }
}

#[windows_core::implement(IMFMediaSource)]
struct FakeSource {
    queue: IMFMediaEventQueue,
    presentation: IMFPresentationDescriptor,
    stream: IMFMediaStream,
    shared: Arc<Shared>,
}

#[windows_core::implement(IMFMediaStream)]
struct FakeStream(Arc<Shared>);

/// Events of a source or of a stream, all from its queue.
macro_rules! events {
    ($name:ident, $this:ident => $queue:expr) => {
        impl IMFMediaEventGenerator_Impl for $name {
            fn GetEvent(
                &self,
                flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
            ) -> Result<IMFMediaEvent> {
                let $this = self;
                // SAFETY: live queue; the arguments are those of the caller.
                unsafe { $queue.GetEvent(flags.0) }
            }

            fn BeginGetEvent(
                &self,
                callback: Ref<IMFAsyncCallback>,
                state: Ref<IUnknown>,
            ) -> Result<()> {
                let $this = self;
                // SAFETY: same.
                unsafe { $queue.BeginGetEvent(callback.as_ref(), state.as_ref()) }
            }

            fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                let $this = self;
                // SAFETY: same.
                unsafe { $queue.EndGetEvent(result.as_ref()) }
            }

            fn QueueEvent(
                &self,
                kind: u32,
                extended: *const GUID,
                status: HRESULT,
                value: *const PROPVARIANT,
            ) -> Result<()> {
                let $this = self;
                // SAFETY: same.
                unsafe { $queue.QueueEventParamVar(kind, extended, status, value) }
            }
        }
    };
}

events!(FakeSource_Impl, this => this.queue);
events!(FakeStream_Impl, this => this.0.queue);

impl IMFMediaSource_Impl for FakeSource_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        self.shared.source()?;
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }

    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        self.shared.source()?;
        // SAFETY: live descriptor.
        unsafe { self.presentation.Clone() }
    }

    fn Start(
        &self,
        _presentation: Ref<IMFPresentationDescriptor>,
        _format: *const GUID,
        position: *const PROPVARIANT,
    ) -> Result<()> {
        if let Behaviour::Refuses(error) = self.shared.device.behaviour {
            return Err(error.into());
        }
        // SAFETY: live queues; `position` is that of the caller.
        unsafe {
            let (none, done) = (GUID::zeroed(), HRESULT(0));
            let kind = MENewStream.0 as u32;
            self.queue
                .QueueEventParamUnk(kind, &none, done, &self.stream)?;
            let kind = MESourceStarted.0 as u32;
            self.queue.QueueEventParamVar(kind, &none, done, position)?;
            let kind = MEStreamStarted.0 as u32;
            self.shared
                .queue
                .QueueEventParamVar(kind, &none, done, position)
        }
    }

    fn Stop(&self) -> Result<()> {
        Ok(())
    }

    fn Pause(&self) -> Result<()> {
        Ok(())
    }

    fn Shutdown(&self) -> Result<()> {
        let source = self.shared.source.lock();
        let source = source.unwrap_or_else(PoisonError::into_inner).take();
        // A second one is an error, as documented.
        let _source = source.ok_or(MF_E_SHUTDOWN)?;
        self.shared.device.watch.released.fetch_add(1, SeqCst);
        // SAFETY: live queues.
        unsafe {
            self.shared.queue.Shutdown()?;
            self.queue.Shutdown()
        }
    }
}

impl IMFMediaStream_Impl for FakeStream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.0.source()
    }

    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.0.descriptor.clone())
    }

    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        self.0.source()?;
        self.0.give(token.as_ref())
    }
}
