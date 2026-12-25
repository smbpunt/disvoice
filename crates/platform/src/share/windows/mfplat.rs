//! Media Foundation loaded at run time (`mfplat.dll`).
//!
//! N editions of Windows do not have Media Foundation without the "Media
//! Feature Pack". A static import (that of the `MF*` functions of the
//! `windows` crate) would then prevent the whole client from starting. The
//! functions used are therefore resolved here through `LoadLibraryExW` (system
//! folder only) and `GetProcAddress`; without the library, sharing
//! is unavailable. The methods of the COM interfaces, called through their
//! vtable, add no import. The libraries of the cameras go through the same
//! loader (`camera::windows::library`).

use std::ffi::c_void;
use std::marker::PhantomData;

use disvoice_client_core::media::MediaError;
use windows::Win32::Foundation::{E_POINTER, FreeLibrary, HMODULE};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSample, MF_VERSION,
    MFSTARTUP_LITE, MFT_ENUM_FLAG, MFT_REGISTER_TYPE_INFO,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, Interface, PCSTR, PCWSTR, s, w};

use super::com::failed;

type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type ShutdownFn = unsafe extern "system" fn() -> HRESULT;
type CreateFn = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateBufferFn = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
type CreateAttributesFn = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type SystemTimeFn = unsafe extern "system" fn() -> i64;
type EnumExFn = unsafe extern "system" fn(
    GUID,
    u32,
    *const MFT_REGISTER_TYPE_INFO,
    *const MFT_REGISTER_TYPE_INFO,
    *mut *mut *mut c_void,
    *mut u32,
) -> HRESULT;

/// `mfplat.dll` loaded and Media Foundation started; on `Drop`,
/// `MFShutdown` then release of the library. Not `Send`: it lives
/// in the thread that uses it.
pub(crate) struct MediaFoundation {
    module: HMODULE,
    api: Mfplat,
    _not_send: PhantomData<*const ()>,
}

/// Functions of `mfplat.dll`. Copyable so it can be stored in a thread's
/// state; valid as long as the [`MediaFoundation`] that returned it lives (a
/// thread's state is always freed before it, see `com::run`).
#[derive(Clone, Copy)]
pub(crate) struct Mfplat {
    startup: StartupFn,
    shutdown: ShutdownFn,
    create_media_type: CreateFn,
    create_sample: CreateFn,
    create_memory_buffer: CreateBufferFn,
    enum_ex: EnumExFn,
    create_attributes: CreateAttributesFn,
    system_time: SystemTimeFn,
}

/// Missing component, as the interface displays it.
pub(crate) const COMPONENT: &str =
    "Media Foundation (édition N de Windows : installer le Media Feature Pack)";

/// Is `mfplat.dll` present? (loaded then released immediately)
pub(super) fn is_present() -> bool {
    load(w!("mfplat.dll")).is_ok_and(|module| {
        // SAFETY: balances the successful load just above.
        let _ = unsafe { FreeLibrary(module) };
        true
    })
}

/// Loads the system library `name`.
pub(crate) fn load(name: PCWSTR) -> windows::core::Result<HMODULE> {
    // SAFETY: system library loaded by its name, in the system
    // folder only (no hijacking through the current folder).
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

/// A library of Media Foundation is missing.
pub(crate) fn absent(_: windows::core::Error) -> MediaError {
    MediaError::Unavailable(format!("{COMPONENT} absent"))
}

/// Resolves `name` in `module`, as type `F` (function pointer).
///
/// # Safety
///
/// `F` is a function pointer with the exact signature of the export
/// `name`.
pub(crate) unsafe fn symbol<F: Copy>(module: HMODULE, name: PCSTR) -> Result<F, MediaError> {
    // SAFETY: module loaded, zero-terminated name (`s!`).
    let Some(address) = (unsafe { GetProcAddress(module, name) }) else {
        // SAFETY: zero-terminated name (`s!`).
        let name = unsafe { name.display() };
        let missing = format!("missing system function: {name}");
        return Err(MediaError::Unavailable(missing));
    };
    if size_of::<F>() != size_of_val(&address) {
        return Err(MediaError::Unavailable(
            "unexpected function pointer".into(),
        ));
    }
    // SAFETY: two function pointers of the same size (checked); the
    // signature is guaranteed by the caller.
    Ok(unsafe { std::mem::transmute_copy::<_, F>(&address) })
}

/// Resolves the functions.
///
/// # Safety
///
/// `module` is `mfplat.dll`, loaded.
unsafe fn resolve(module: HMODULE) -> Result<Mfplat, MediaError> {
    // SAFETY: signatures copied from the `link!` macros of `windows` 0.62.2
    // (`Win32/Media/MediaFoundation/mod.rs`).
    unsafe {
        Ok(Mfplat {
            startup: symbol(module, s!("MFStartup"))?,
            shutdown: symbol(module, s!("MFShutdown"))?,
            create_media_type: symbol(module, s!("MFCreateMediaType"))?,
            create_sample: symbol(module, s!("MFCreateSample"))?,
            create_memory_buffer: symbol(module, s!("MFCreateMemoryBuffer"))?,
            enum_ex: symbol(module, s!("MFTEnumEx"))?,
            create_attributes: symbol(module, s!("MFCreateAttributes"))?,
            system_time: symbol(module, s!("MFGetSystemTime"))?,
        })
    }
}

impl MediaFoundation {
    /// Loads `mfplat.dll` and calls `MFStartup` (without the network
    /// sources); `Unavailable` if the library is missing.
    pub(crate) fn start() -> Result<Self, MediaError> {
        let module = load(w!("mfplat.dll")).map_err(absent)?;
        // SAFETY: `module` is `mfplat.dll`, loaded just above.
        let resolved = unsafe { resolve(module) }.and_then(|api| {
            // SAFETY: function resolved, library loaded; balanced
            // by `MFShutdown` on `Drop`, only if it succeeded.
            unsafe { (api.startup)(MF_VERSION, MFSTARTUP_LITE) }
                .ok()
                .map_err(failed("MFStartup"))?;
            Ok(api)
        });
        match resolved {
            Ok(api) => Ok(Self {
                module,
                api,
                _not_send: PhantomData,
            }),
            Err(error) => {
                // SAFETY: balances the successful load.
                let _ = unsafe { FreeLibrary(module) };
                Err(error)
            }
        }
    }

    pub(crate) fn api(&self) -> Mfplat {
        self.api
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        // SAFETY: balances the successful `MFStartup`, then the load;
        // no pointer of this library is called afterwards.
        unsafe {
            let _ = (self.api.shutdown)();
            let _ = FreeLibrary(self.module);
        }
    }
}

/// Interface returned in `raw` by a successful creation function.
///
/// # Safety
///
/// If `result` is a success, `raw` is null or carries an owned
/// reference to an interface `T`.
pub(crate) unsafe fn owned<T: Interface>(
    result: HRESULT,
    raw: *mut c_void,
) -> windows::core::Result<T> {
    result.ok()?;
    if raw.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: owned reference (caller's guarantee), taken back once.
    Ok(unsafe { T::from_raw(raw) })
}

impl Mfplat {
    /// Empty attribute store, for `count` values.
    pub(crate) fn create_attributes(self, count: u32) -> Result<IMFAttributes, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: library loaded (see the type); local output that
        // receives an owned reference.
        unsafe { owned((self.create_attributes)(&mut raw, count), raw) }
            .map_err(failed("MFCreateAttributes"))
    }

    /// Time of the system in 100 ns units, on the clock of
    /// `QueryPerformanceCounter`.
    pub(crate) fn system_time(self) -> i64 {
        // SAFETY: library loaded; the function takes and keeps nothing.
        unsafe { (self.system_time)() }
    }

    pub(crate) fn create_media_type(self) -> Result<IMFMediaType, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: library loaded (see the type); local output that
        // receives an owned reference.
        unsafe { owned((self.create_media_type)(&mut raw), raw) }
            .map_err(failed("MFCreateMediaType"))
    }

    pub(crate) fn create_sample(self) -> Result<IMFSample, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: same.
        unsafe { owned((self.create_sample)(&mut raw), raw) }.map_err(failed("MFCreateSample"))
    }

    pub(crate) fn create_memory_buffer(self, length: u32) -> Result<IMFMediaBuffer, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: same.
        unsafe { owned((self.create_memory_buffer)(length, &mut raw), raw) }
            .map_err(failed("MFCreateMemoryBuffer"))
    }

    /// `MFTEnumEx`: activation objects of the MFTs of `category` that
    /// transform `input` into `output`. The array returned by the system is
    /// freed here (`CoTaskMemFree`), the objects taken back one by one.
    pub(super) fn enum_ex(
        self,
        category: GUID,
        flags: MFT_ENUM_FLAG,
        input: &MFT_REGISTER_TYPE_INFO,
        output: &MFT_REGISTER_TYPE_INFO,
    ) -> Result<Vec<IMFActivate>, MediaError> {
        let mut array: *mut *mut c_void = std::ptr::null_mut();
        let mut count = 0u32;
        // SAFETY: library loaded; filters read during the call; the
        // outputs are local.
        unsafe {
            (self.enum_ex)(
                category,
                flags.0 as u32,
                input,
                output,
                &mut array,
                &mut count,
            )
        }
        .ok()
        .map_err(failed("MFTEnumEx"))?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: `count` owned pointers (possibly null), each
        // taken back once; the array, allocated by `CoTaskMemAlloc`, is
        // freed once afterwards.
        unsafe {
            let raws = std::slice::from_raw_parts(array, count as usize);
            let activates = raws
                .iter()
                .filter(|raw| !raw.is_null())
                .map(|&raw| IMFActivate::from_raw(raw))
                .collect();
            windows::Win32::System::Com::CoTaskMemFree(Some(array.cast_const().cast()));
            Ok(activates)
        }
    }
}
