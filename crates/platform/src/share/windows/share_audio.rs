//! Son du partage (F122) : bouclage WASAPI par processus. Pour une fenêtre,
//! le son de son processus et de ses enfants ; pour un écran, tout le son
//! sauf celui de Disvoice (ce processus et ses enfants), donc sans la voix
//! des autres participants.
//!
//! Un fil par capture, dans l'appartement COM multithread et inscrit à
//! MMCSS (tâche « Audio ») : activation du client audio, initialisé comme
//! dans l'exemple « ApplicationLoopback » de Microsoft (mode événementiel,
//! conversion par WASAPI, durée de tampon laissée au système), puis lecture
//! des paquets à chaque signal, convertis en stéréo `f32` 48 kHz
//! ([`write_packet`]) dans un tampon alloué avant la boucle, et écrits dans
//! le [`ShareAudioSink`] : ni allocation ni verrou dans la boucle. Le fil
//! s'arrête quand la source est lâchée ou que la chaîne ferme sa file, en
//! moins de [`WAIT_MS`] ms.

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

/// Attente maximale d'un signal du système avant de revérifier l'arrêt.
const WAIT_MS: u32 = 20;

/// Trames stéréo du tampon de conversion (200 ms, bien plus qu'un paquet
/// du système : un paquet plus grand est converti en plusieurs fois).
const SCRATCH_FRAMES: usize = (SAMPLE_RATE / 5) as usize;

/// Quel son capturer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Loopback {
    /// Ce processus et ses enfants (une fenêtre).
    IncludeTree(u32),
    /// Tout sauf ce processus et ses enfants (un écran, sans Disvoice).
    ExcludeTree(u32),
}

/// Son d'une application ou du système, capturé à partir de `start`.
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
        // Ordre d'arrêt, vu en moins de `WAIT_MS` par la boucle ; le champ
        // `_thread` attend ensuite la fin du fil, au plus 2 s.
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Événement du système signalé par WASAPI à chaque paquet, fermé à la fin.
struct Event(HANDLE);

impl Event {
    fn new() -> Result<Self, MediaError> {
        // SAFETY: événement anonyme à réarmement automatique, sans attributs.
        unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map(Self)
            .map_err(failed("CreateEventW"))
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: poignée créée par `Event::new`, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Inscription du fil à MMCSS (tâche « Audio »), retirée à la fin. Un refus
/// est seulement journalisé : la capture marche aussi sans priorité.
struct Mmcss(Option<HANDLE>);

impl Mmcss {
    fn join() -> Self {
        let mut index = 0u32;
        // SAFETY: nom de tâche constant, index local écrit pendant l'appel.
        match unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut index) } {
            Ok(handle) => Self(Some(handle)),
            Err(error) => {
                tracing::debug!("MMCSS refusé pour le son du partage : {error}");
                Self(None)
            }
        }
    }
}

impl Drop for Mmcss {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: poignée rendue par `AvSetMmThreadCharacteristicsW`
            // dans ce même fil, rendue une seule fois.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// `WAVEFORMATEX` d'un format demandé, à 48 kHz.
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

/// Initialise le client avec le premier format accepté ([`ATTEMPTS`]),
/// comme l'exemple « ApplicationLoopback » : bouclage, mode événementiel,
/// conversion par WASAPI, durée et période du tampon à zéro (laissées au
/// système).
fn initialize(client: &IAudioClient) -> Result<CaptureFormat, MediaError> {
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
    let mut last = None;
    for format in ATTEMPTS {
        let wave = wave_format(format);
        // SAFETY: format complet, local, lu pendant l'appel seulement.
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

/// Client prêt : initialisé, relié à son événement, démarré.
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
        // SAFETY: client initialisé en mode événementiel ; l'événement vit
        // aussi longtemps que le flux (champ du même `Stream`).
        unsafe { client.SetEventHandle(event.0) }.map_err(failed("SetEventHandle"))?;
        // SAFETY: service de capture d'un client initialisé, puis démarrage.
        let capture: IAudioCaptureClient =
            unsafe { client.GetService() }.map_err(failed("IAudioCaptureClient"))?;
        // SAFETY: client initialisé ; arrêté par `Drop`.
        unsafe { client.Start() }.map_err(failed("IAudioClient::Start"))?;
        Ok(Self {
            client,
            capture,
            event,
            format,
        })
    }

    /// Attend un paquet, au plus [`WAIT_MS`] ms.
    fn wait(&self) -> Result<(), MediaError> {
        // SAFETY: poignée valide tant que `self` vit.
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
        // SAFETY: arrêt du flux démarré par `open`, dans le même fil.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Corps du fil : activation, initialisation, boucle de lecture.
fn run(loopback: Loopback, mut sink: ShareAudioSink, stop: &AtomicBool, ready: &Ready) {
    let started = ComApartment::multithreaded().and_then(|com| Ok((com, Stream::open(loopback)?)));
    let (_com, stream) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // Appelant parti (démarrage trop lent) : rien à capturer.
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
            tracing::warn!("son du partage arrêté : {error}");
            break;
        }
    }
}

/// Lit tous les paquets disponibles et les écrit dans `sink`. N'alloue
/// rien et ne prend aucun verrou.
fn drain(
    stream: &Stream,
    scratch: &mut [f32],
    sink: &mut ShareAudioSink,
) -> Result<(), MediaError> {
    let (capture, format) = (&stream.capture, stream.format);
    loop {
        // SAFETY: taille du prochain paquet, client démarré.
        let packet = unsafe { capture.GetNextPacketSize() }.map_err(failed("GetNextPacketSize"))?;
        if packet == 0 {
            return Ok(());
        }
        let mut data = std::ptr::null_mut();
        let mut frames = 0u32;
        let mut flags = 0u32;
        // SAFETY: paquet prêté par le système jusqu'à `ReleaseBuffer`, appelé
        // ci-dessous dans tous les cas ; il fait `frames` trames du format
        // demandé à l'initialisation.
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(failed("GetBuffer"))?;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
        let length = frames as usize * format.frame_bytes();
        let bytes: &[u8] = if silent {
            &[]
        } else {
            // SAFETY: `length` octets lisibles jusqu'à `ReleaseBuffer`.
            unsafe { std::slice::from_raw_parts(data.cast_const(), length) }
        };
        write_packet(format, bytes, frames as usize, scratch, |chunk| {
            sink.write(chunk);
        });
        // SAFETY: rend le paquet lu ; `bytes` ne sert plus.
        unsafe { capture.ReleaseBuffer(frames) }.map_err(failed("ReleaseBuffer"))?;
    }
}
