//! Share sound (F122): per-process WASAPI loopback. For a window,
//! the sound of its process and its children; for a screen, all the sound
//! except Disvoice's (this process and its children), hence without the voice
//! of the other participants.
//!
//! One thread per capture, in the multithreaded COM apartment and registered with
//! MMCSS ("Audio" task): activation of the audio client, initialised as
//! in Microsoft's "ApplicationLoopback" sample (event mode,
//! conversion by WASAPI, buffer duration left to the system), then reading
//! of the packets at each signal, converted to `f32` 48 kHz stereo
//! ([`write_packet`]) in a buffer allocated before the loop, and written into
//! the [`ShareAudioSink`]: no allocation or lock in the loop. The thread
//! stops when the source is dropped or the pipeline closes its queue, in
//! less than [`WAIT_MS`] ms.

mod activation;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use disvoice_client_core::media::{MediaError, ShareAudioSink, ShareAudioSource};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient,
    IAudioClient, WAVEFORMATEX,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
    WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

use super::audio_format::{ATTEMPTS, CaptureFormat, SAMPLE_RATE, write_packet};
use super::com::{ComApartment, ComThread, Ready, failed};

/// Maximum wait for a system signal before rechecking the stop.
const WAIT_MS: u32 = 20;

/// Stereo frames of the conversion buffer (200 ms, far more than a system
/// packet: a larger packet is converted in several passes).
const SCRATCH_FRAMES: usize = (SAMPLE_RATE / 5) as usize;

/// Which sound to capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Loopback {
    /// This process and its children (a window).
    IncludeTree(u32),
    /// Everything except this process and its children (a screen, without Disvoice).
    ExcludeTree(u32),
}

/// Sound of an application or of the system, captured from `start`.
pub(super) struct ProcessLoopback {
    loopback: Loopback,
    running: Option<Running>,
}

struct Running {
    stop: Arc<AtomicBool>,
    _thread: ComThread,
}

impl ProcessLoopback {
    pub(super) fn new(loopback: Loopback) -> Self {
        Self {
            loopback,
            running: None,
        }
    }
}

impl ShareAudioSource for ProcessLoopback {
    fn again(&self) -> Box<dyn ShareAudioSource> {
        Box::new(Self::new(self.loopback))
    }

    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError> {
        self.running = None;
        let stop = Arc::new(AtomicBool::new(false));
        let loopback = self.loopback;
        let flag = Arc::clone(&stop);
        let thread = ComThread::spawn("son du partage", move |ready| {
            run(loopback, sink, &flag, ready);
        })?;
        self.running = Some(Running {
            stop,
            _thread: thread,
        });
        Ok(())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Stop order, seen within `WAIT_MS` by the loop; the `_thread`
        // field then waits for the thread to end, at most 2 s.
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// System event signalled by WASAPI at each packet, closed at the end.
struct Event(HANDLE);

impl Event {
    fn new() -> Result<Self, MediaError> {
        // SAFETY: anonymous auto-reset event, without attributes.
        unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map(Self)
            .map_err(failed("CreateEventW"))
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: handle created by `Event::new`, closed only once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Registration of the thread with MMCSS ("Audio" task), removed at the end. A refusal
/// is only logged: the capture also works without priority.
struct Mmcss(Option<HANDLE>);

impl Mmcss {
    fn join() -> Self {
        let mut index = 0u32;
        // SAFETY: constant task name, local index written during the call.
        match unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut index) } {
            Ok(handle) => Self(Some(handle)),
            Err(error) => {
                tracing::debug!("MMCSS refused for the share sound: {error}");
                Self(None)
            }
        }
    }
}

impl Drop for Mmcss {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: handle returned by `AvSetMmThreadCharacteristicsW`
            // in this same thread, returned only once.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// `WAVEFORMATEX` of a requested format, at 48 kHz.
fn wave_format(format: CaptureFormat) -> WAVEFORMATEX {
    let fields = format.wave_fields();
    WAVEFORMATEX {
        wFormatTag: fields.tag,
        nChannels: fields.channels,
        nSamplesPerSec: fields.samples_per_sec,
        nAvgBytesPerSec: fields.avg_bytes_per_sec,
        nBlockAlign: fields.block_align,
        wBitsPerSample: fields.bits_per_sample,
        cbSize: 0,
    }
}

/// Initialises the client with the first accepted format ([`ATTEMPTS`]),
/// like the "ApplicationLoopback" sample: loopback, event mode,
/// conversion by WASAPI, buffer duration and period at zero (left to the
/// system).
fn initialize(client: &IAudioClient) -> Result<CaptureFormat, MediaError> {
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
    let mut last = None;
    for format in ATTEMPTS {
        let wave = wave_format(format);
        // SAFETY: complete format, local, read during the call only.
        let result =
            unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &wave, None) };
        match result {
            Ok(()) => return Ok(format),
            Err(error) => last = Some(error),
        }
    }
    Err(MediaError::Unavailable(format!(
        "bouclage audio : aucun format accepté ({})",
        last.map(|error| error.to_string()).unwrap_or_default()
    )))
}

/// Client ready: initialised, linked to its event, started.
struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Event,
    format: CaptureFormat,
}

impl Stream {
    fn open(loopback: Loopback) -> Result<Self, MediaError> {
        let client = activation::activate(loopback)?;
        let format = initialize(&client)?;
        let event = Event::new()?;
        // SAFETY: client initialised in event mode; the event lives
        // as long as the stream (field of the same `Stream`).
        unsafe { client.SetEventHandle(event.0) }.map_err(failed("SetEventHandle"))?;
        // SAFETY: capture service of an initialised client, then start.
        let capture: IAudioCaptureClient =
            unsafe { client.GetService() }.map_err(failed("IAudioCaptureClient"))?;
        // SAFETY: client initialised; stopped by `Drop`.
        unsafe { client.Start() }.map_err(failed("IAudioClient::Start"))?;
        Ok(Self {
            client,
            capture,
            event,
            format,
        })
    }

    /// Waits for a packet, at most [`WAIT_MS`] ms.
    fn wait(&self) -> Result<(), MediaError> {
        // SAFETY: handle valid as long as `self` lives.
        let waited = unsafe { WaitForSingleObject(self.event.0, WAIT_MS) };
        if waited == WAIT_OBJECT_0 || waited == WAIT_TIMEOUT {
            Ok(())
        } else {
            Err(MediaError::Codec(format!(
                "attente du son en échec ({:#x})",
                waited.0
            )))
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stop of the stream started by `open`, in the same thread.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Thread body: activation, initialisation, read loop.
fn run(loopback: Loopback, mut sink: ShareAudioSink, stop: &AtomicBool, ready: &Ready) {
    let started = ComApartment::multithreaded().and_then(|com| Ok((com, Stream::open(loopback)?)));
    let (_com, stream) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // Caller gone (start too slow): nothing to capture.
    if ready.send(Ok(())).is_err() {
        return;
    }
    let _mmcss = Mmcss::join();
    let mut scratch = vec![0.0f32; SCRATCH_FRAMES * 2];
    while !stop.load(Ordering::Relaxed) && !sink.is_closed() {
        if let Err(error) = stream
            .wait()
            .and_then(|()| drain(&stream, &mut scratch, &mut sink))
        {
            tracing::warn!("share sound stopped: {error}");
            break;
        }
    }
}

/// Reads all available packets and writes them into `sink`. Allocates
/// nothing and takes no lock.
fn drain(
    stream: &Stream,
    scratch: &mut [f32],
    sink: &mut ShareAudioSink,
) -> Result<(), MediaError> {
    let (capture, format) = (&stream.capture, stream.format);
    loop {
        // SAFETY: size of the next packet, client started.
        let packet = unsafe { capture.GetNextPacketSize() }.map_err(failed("GetNextPacketSize"))?;
        if packet == 0 {
            return Ok(());
        }
        let mut data = std::ptr::null_mut();
        let mut frames = 0u32;
        let mut flags = 0u32;
        // SAFETY: packet lent by the system until `ReleaseBuffer`, called
        // below in all cases; it is `frames` frames of the format
        // requested at initialisation.
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(failed("GetBuffer"))?;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
        let length = frames as usize * format.frame_bytes();
        let bytes: &[u8] = if silent {
            &[]
        } else {
            // SAFETY: `length` bytes readable until `ReleaseBuffer`.
            unsafe { std::slice::from_raw_parts(data.cast_const(), length) }
        };
        write_packet(format, bytes, frames as usize, scratch, |chunk| {
            sink.write(chunk);
        });
        // SAFETY: returns the read packet; `bytes` is no longer used.
        unsafe { capture.ReleaseBuffer(frames) }.map_err(failed("ReleaseBuffer"))?;
    }
}
