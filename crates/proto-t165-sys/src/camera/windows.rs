//! Media Foundation: the devices of the system, a source reader that
//! converts to NV12 and reduces by itself. Type-checked from a Mac, never
//! linked nor run. `mfplat.dll`, `mf.dll` and `mfreadwrite.dll` are imported
//! directly here; the client must load them at run time (CI rule).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSample, IMFSourceReader,
    IMFSourceReaderEx, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
    MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED,
    MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFMediaType_Video,
    MFSTARTUP_LITE, MFShutdown, MFStartup, MFVideoFormat_NV12,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{Error, GUID, Interface, PWSTR, Result};

use super::{Access, CameraEvent, CameraInfo, Nv12};
use crate::format::{CameraFormat, choose};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// COM and Media Foundation, for the thread that uses them.
struct Started;

impl Started {
    fn new() -> Result<Self> {
        // SAFETY: balanced by `Drop`, on the same thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_LITE) {
                CoUninitialize();
                return Err(error);
            }
        }
        Ok(Self)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // SAFETY: started by `new`.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

/// What the person must read, from the code of the system.
fn explain(error: &Error) -> String {
    let code = error.code();
    let words = if code == E_ACCESSDENIED {
        "accès à la caméra refusé dans les réglages de Windows"
    } else if code == MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED
        || code == MF_E_HW_MFT_FAILED_START_STREAMING
    {
        "caméra déjà prise par une autre application"
    } else if code == MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED {
        "caméra débranchée"
    } else {
        "erreur"
    };
    format!("{words} ({:#010x} {})", code.0, error.message())
}

/// Devices, not activated: nothing is opened, no light.
fn activates() -> Result<Vec<IMFActivate>> {
    let mut attributes: Option<IMFAttributes> = None;
    // SAFETY: outputs valid during the calls; the array and its references
    // are ours, taken one by one then freed.
    unsafe {
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or_else(Error::empty)?;
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let (mut array, mut count) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32);
        MFEnumDeviceSources(&attributes, &mut array, &mut count)?;
        let found = (0..count as usize)
            .filter_map(|index| std::ptr::read(array.add(index)))
            .collect();
        CoTaskMemFree(Some(array.cast_const().cast()));
        Ok(found)
    }
}

fn text(activate: &IMFActivate, key: &GUID) -> Result<String> {
    let (mut value, mut length) = (PWSTR::null(), 0u32);
    // SAFETY: string allocated by the call, copied, then freed.
    unsafe {
        activate.GetAllocatedString(key, &mut value, &mut length)?;
        let copied = value.to_string().unwrap_or_default();
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        Ok(copied)
    }
}

/// Runs `work` on its own thread, with COM and Media Foundation.
fn apart<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    std::thread::spawn(move || {
        let _started = Started::new()?;
        work()
    })
    .join()
    .map_err(|_| "thread de la caméra perdu".to_owned())?
    .map_err(|error| explain(&error))
}

/// The formats stay empty: reading them would activate the device.
pub fn list() -> std::result::Result<Vec<CameraInfo>, String> {
    apart(|| {
        activates()?
            .iter()
            .map(|activate| {
                Ok(CameraInfo {
                    id: text(activate, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)?,
                    name: text(activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)?,
                    formats: Vec::new(),
                })
            })
            .collect()
    })
}

/// A desktop application has no question to ask: the refusal comes at the
/// opening.
pub fn access() -> Access {
    Access::Unknown
}

pub fn ask(done: impl Fn(bool) + Send + 'static) {
    done(true);
}

pub fn state(_: &str) -> String {
    "connu seulement à l'ouverture".into()
}

pub fn open_settings() {
    let _ = std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-webcam")
        .spawn();
}

/// Open camera; dropping it waits for the end of its thread, which shuts the
/// device down (a read under way ends with the next image).
pub struct Camera {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Camera {
    pub fn open(
        id: &str,
        wanted: (u32, u32),
        fps: f64,
        out: Sender<CameraEvent>,
    ) -> std::result::Result<(Self, String), String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (id, asked) = (id.to_owned(), Arc::clone(&stop));
        let (opened, answer) = channel();
        let thread = std::thread::spawn(move || {
            let run = || -> Result<()> {
                let _started = Started::new()?;
                let device = Device::open(&id, wanted, fps)?;
                let _ = opened.send(Ok(device.done.clone()));
                device.read(&asked, &out)
            };
            if let Err(error) = run() {
                let words = explain(&error);
                // Before the opening, the caller hears of it; after, the
                // events do.
                if opened.send(Err(words.clone())).is_err() {
                    let _ = out.send(CameraEvent::Lost(words));
                }
            }
        });
        let camera = Self {
            stop,
            thread: Some(thread),
        };
        let done = answer.recv().map_err(|_| "thread de la caméra perdu".to_owned())??;
        Ok((camera, done))
    }
}

struct Device {
    source: IMFMediaSource,
    reader: IMFSourceReader,
    size: (u32, u32),
    done: String,
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: live source; releases the camera, light included, without
        // waiting for the last reference.
        let _ = unsafe { self.source.Shutdown() };
    }
}

fn pair(kind: &IMFMediaType, key: &GUID) -> (u32, u32) {
    // SAFETY: reads an attribute; absent, it counts as zero.
    let packed = unsafe { kind.GetUINT64(key) }.unwrap_or(0);
    ((packed >> 32) as u32, packed as u32)
}

impl Device {
    fn open(id: &str, wanted: (u32, u32), fps: f64) -> Result<Self> {
        let link = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK;
        let activate = activates()?
            .into_iter()
            .find(|activate| text(activate, link).is_ok_and(|found| found == id))
            .ok_or_else(|| Error::from(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED))?;
        // SAFETY: calls on live objects, on the thread that created them.
        unsafe {
            let source: IMFMediaSource = activate.ActivateObject()?;
            let mut attributes: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.ok_or_else(Error::empty)?;
            attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attributes)?;
            let mut native: Vec<IMFMediaType> = Vec::new();
            while let Ok(kind) = reader.GetNativeMediaType(STREAM, native.len() as u32) {
                native.push(kind);
            }
            let formats: Vec<CameraFormat> = native
                .iter()
                .map(|kind| {
                    let (width, height) = pair(kind, &MF_MT_FRAME_SIZE);
                    let (count, over) = pair(kind, &MF_MT_FRAME_RATE);
                    let subtype = kind.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default();
                    CameraFormat {
                        width,
                        height,
                        max_fps: f64::from(count) / f64::from(over.max(1)),
                        // First word of the subtype: "NV12", "YUY2", "MJPG".
                        code: subtype.data1.swap_bytes(),
                    }
                })
                .collect();
            let index = choose(&formats, wanted.0, wanted.1, fps)
                .ok_or_else(|| Error::from(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED))?;
            let chosen = formats[index];
            let size = fit((chosen.width, chosen.height), wanted);
            reader
                .cast::<IMFSourceReaderEx>()?
                .SetNativeMediaType(STREAM, &native[index])?;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            output.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(size.0) << 32 | u64::from(size.1))?;
            reader.SetCurrentMediaType(STREAM, None, &output)?;
            let current = pair(&reader.GetCurrentMediaType(STREAM)?, &MF_MT_FRAME_SIZE);
            Ok(Self {
                source,
                reader,
                size: current,
                done: format!(
                    "format choisi {}x{} {} à {:.0} images/s, sortie demandée {}x{}, obtenue {}x{}",
                    chosen.width, chosen.height, super::code(chosen.code), chosen.max_fps,
                    size.0, size.1, current.0, current.1
                ),
            })
        }
    }

    /// Reads until told to stop; the light comes on at the first read.
    fn read(&self, stop: &AtomicBool, out: &Sender<CameraEvent>) -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            let mut sample: Option<IMFSample> = None;
            let mut flags = 0u32;
            // SAFETY: outputs valid during the call, which waits for an image.
            unsafe {
                self.reader
                    .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            }
            if let Some(sample) = sample
                && let Some(image) = self.copy(&sample)?
                && out.send(CameraEvent::Image(image)).is_err()
            {
                break;
            }
        }
        Ok(())
    }

    fn copy(&self, sample: &IMFSample) -> Result<Option<Nv12>> {
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let rows = height * 3 / 2;
        // SAFETY: buffer locked during the copy, `length` readable bytes.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut base, mut length) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut base, None, Some(&mut length))?;
            let bytes = std::slice::from_raw_parts(base, length as usize);
            // The stride is the length shared between the rows.
            let stride = bytes.len() / rows.max(1);
            let data = (stride >= width).then(|| {
                bytes
                    .chunks(stride)
                    .take(rows)
                    .flat_map(|row| &row[..width.min(row.len())])
                    .copied()
                    .collect::<Vec<u8>>()
            });
            buffer.Unlock()?;
            Ok(data.filter(|data| data.len() == width * rows).map(|data| Nv12 {
                width: self.size.0,
                height: self.size.1,
                full_range: false,
                data,
            }))
        }
    }
}

/// Largest even size of the shape of `from` in `bounds`, never larger.
fn fit(from: (u32, u32), bounds: (u32, u32)) -> (u32, u32) {
    let ratio = (f64::from(bounds.0) / f64::from(from.0))
        .min(f64::from(bounds.1) / f64::from(from.1))
        .min(1.0);
    let even = |side: u32| ((f64::from(side) * ratio).round() as u32 & !1).max(2);
    (even(from.0), even(from.1))
}
