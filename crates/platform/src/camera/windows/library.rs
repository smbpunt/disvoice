//! Media Foundation for the cameras: `mf.dll` and `mfreadwrite.dll`, loaded at
//! run time like `mfplat.dll` (`share::windows::mfplat`), and started on each
//! thread that uses them.

use std::ffi::c_void;
use std::ptr::null_mut;

use disvoice_client_core::media::MediaError;
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFSourceReader,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{HRESULT, Interface as _, s, w};

use crate::share::windows::com::ComApartment;
use crate::share::windows::mfplat::{MediaFoundation, Mfplat, absent, load, owned, symbol};

type EnumFn = unsafe extern "system" fn(*mut c_void, *mut *mut *mut c_void, *mut u32) -> HRESULT;
type ReaderFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

/// Functions of the two libraries, for as long as the client runs.
#[derive(Clone, Copy)]
pub(super) struct Library {
    enum_sources: EnumFn,
    create_reader: ReaderFn,
}

impl Library {
    /// Loads them; an error if this Windows does not have them. Never
    /// unloaded: Media Foundation may still run their code on its own threads
    /// when a camera has just been released.
    pub(super) fn load() -> Result<Self, MediaError> {
        let devices = load(w!("mf.dll")).map_err(absent)?;
        let reader = load(w!("mfreadwrite.dll")).map_err(absent)?;
        // SAFETY: signatures copied from the `link!` macros of `windows` 0.62.2
        // (`Win32/Media/MediaFoundation/mod.rs`).
        unsafe {
            Ok(Self {
                enum_sources: symbol(devices, s!("MFEnumDeviceSources"))?,
                create_reader: symbol(reader, s!("MFCreateSourceReaderFromMediaSource"))?,
            })
        }
    }
}

/// COM and Media Foundation on the current thread, given back there when
/// dropped, Media Foundation first.
pub(super) struct Session {
    library: Library,
    media: MediaFoundation,
    _com: ComApartment,
}

impl Session {
    pub(super) fn start(library: Library) -> Result<Self, MediaError> {
        let com = ComApartment::multithreaded()?;
        Ok(Self {
            library,
            media: MediaFoundation::start()?,
            _com: com,
        })
    }

    pub(super) fn api(&self) -> Mfplat {
        self.media.api()
    }

    /// `MFEnumDeviceSources`: devices that match `wanted`, described and not
    /// opened.
    pub(super) fn devices(
        &self,
        wanted: &IMFAttributes,
    ) -> windows::core::Result<Vec<IMFActivate>> {
        let (mut array, mut count) = (null_mut::<*mut c_void>(), 0u32);
        // SAFETY: library loaded (see `Library`); live attributes, and local
        // outputs.
        unsafe { (self.library.enum_sources)(wanted.as_raw(), &mut array, &mut count) }.ok()?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: `count` owned pointers, each taken back once; the array,
        // allocated by `CoTaskMemAlloc`, is freed once afterwards.
        unsafe {
            let raws = std::slice::from_raw_parts(array, count as usize);
            let devices = raws.iter().filter(|raw| !raw.is_null());
            let devices = devices.map(|&raw| IMFActivate::from_raw(raw)).collect();
            CoTaskMemFree(Some(array.cast_const().cast()));
            Ok(devices)
        }
    }

    /// `MFCreateSourceReaderFromMediaSource`: reader of the images of
    /// `source`, set by `attributes`.
    pub(super) fn reader(
        &self,
        source: &IMFMediaSource,
        attributes: &IMFAttributes,
    ) -> windows::core::Result<IMFSourceReader> {
        let mut raw = null_mut();
        // SAFETY: library loaded; live objects, and a local output that
        // receives an owned reference.
        unsafe {
            let create = self.library.create_reader;
            owned(create(source.as_raw(), attributes.as_raw(), &mut raw), raw)
        }
    }
}

/// Runs `work` on a thread of its own, with Media Foundation: the caller may
/// have another kind of COM apartment, as the thread of the interface does.
pub(super) fn apart<T: Send>(
    library: Library,
    work: impl FnOnce(&Session) -> Result<T, MediaError> + Send,
) -> Result<T, MediaError> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("disvoice-cameras".into())
            .spawn_scoped(scope, move || work(&Session::start(library)?))
            .map_err(|error| MediaError::Unavailable(format!("thread: {error}")))?
            .join()
            .unwrap_or(Err(MediaError::Stopped))
    })
}
