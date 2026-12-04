//! Son du partage (F122) : bouclage WASAPI par processus. Pour une fenêtre,
//! le son de son processus et de ses enfants ; pour un écran, tout le son
//! sauf celui de Disvoice (ce processus et ses enfants), donc sans la voix
//! des autres participants.
//!
//! Un fil par capture, dans l'appartement COM multithread : activation du
//! client audio, puis lecture des paquets toutes les 10 ms, convertis en
//! stéréo `f32` 48 kHz ([`to_stereo`]) dans un tampon alloué avant la
//! boucle, et écrits dans le [`ShareAudioSink`] : ni allocation ni verrou
//! dans la boucle. Le fil s'arrête quand la source est lâchée ou que la
//! chaîne ferme sa file, en moins de 10 ms.

mod activation;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::media::{MediaError, ShareAudioSink, ShareAudioSource};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, WAVEFORMATEX,
};

use super::audio_format::{ATTEMPTS, CaptureFormat, SAMPLE_RATE, to_stereo};
use super::com::{ComApartment, ComThread, Ready, failed};

/// Durée du tampon du système, en 100 ns (200 ms).
const BUFFER_TICKS: i64 = 2_000_000;

/// Pause entre deux lectures des paquets.
const POLL: Duration = Duration::from_millis(10);

/// Trames stéréo du tampon de conversion (200 ms, la taille du tampon du
/// système : un paquet plus grand est converti en plusieurs fois).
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
        // Ordre d'arrêt, vu en moins de 10 ms par la boucle ; le champ
        // `_thread` attend ensuite la fin du fil, au plus 2 s.
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// `WAVEFORMATEX` d'un format demandé, à 48 kHz.
fn wave_format(format: CaptureFormat) -> WAVEFORMATEX {
    let block = format.frame_bytes() as u16;
    WAVEFORMATEX {
        wFormatTag: format.format_tag(),
        nChannels: format.channels,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: (format.sample_bytes() * 8) as u16,
        cbSize: 0,
    }
}

/// Initialise le client avec le premier format accepté ([`ATTEMPTS`]).
fn initialize(client: &IAudioClient) -> Result<CaptureFormat, MediaError> {
    let mut last = None;
    for (format, convert) in ATTEMPTS {
        let mut flags = AUDCLNT_STREAMFLAGS_LOOPBACK;
        if convert {
            flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        }
        let wave = wave_format(format);
        // SAFETY: format complet, local, lu pendant l'appel seulement ;
        // mode partagé, tampon de 200 ms.
        let result = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER_TICKS,
                0,
                &wave,
                None,
            )
        };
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

/// Corps du fil : activation, initialisation, boucle de lecture.
fn run(loopback: Loopback, mut sink: ShareAudioSink, stop: &AtomicBool, ready: &Ready) {
    let started = ComApartment::multithreaded().and_then(|com| {
        let client = activation::activate(loopback)?;
        let format = initialize(&client)?;
        // SAFETY: service de capture d'un client initialisé, puis démarrage.
        let capture: IAudioCaptureClient =
            unsafe { client.GetService() }.map_err(failed("IAudioCaptureClient"))?;
        // SAFETY: client initialisé ; arrêté à la fin de ce fil.
        unsafe { client.Start() }.map_err(failed("IAudioClient::Start"))?;
        Ok((com, client, capture, format))
    });
    let (_com, client, capture, format) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // Appelant parti (démarrage trop lent) : rien à capturer.
    let abandoned = ready.send(Ok(())).is_err();
    let mut scratch = vec![0.0f32; SCRATCH_FRAMES * 2];
    while !abandoned && !stop.load(Ordering::Relaxed) && !sink.is_closed() {
        std::thread::sleep(POLL);
        if let Err(error) = drain(&capture, format, &mut scratch, &mut sink) {
            tracing::warn!("son du partage arrêté : {error}");
            break;
        }
    }
    // SAFETY: arrêt du flux démarré plus haut, dans le même fil.
    let _ = unsafe { client.Stop() };
}

/// Lit tous les paquets disponibles et les écrit dans `sink`. N'alloue
/// rien et ne prend aucun verrou.
fn drain(
    capture: &IAudioCaptureClient,
    format: CaptureFormat,
    scratch: &mut [f32],
    sink: &mut ShareAudioSink,
) -> Result<(), MediaError> {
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
        write_packet(format, bytes, frames as usize, scratch, sink);
        // SAFETY: rend le paquet lu ; `bytes` ne sert plus.
        unsafe { capture.ReleaseBuffer(frames) }.map_err(failed("ReleaseBuffer"))?;
    }
}

/// Convertit un paquet (`bytes` vide : `frames` trames de silence) et
/// l'écrit dans `sink`, par morceaux de la taille de `scratch`.
fn write_packet(
    format: CaptureFormat,
    bytes: &[u8],
    frames: usize,
    scratch: &mut [f32],
    sink: &mut ShareAudioSink,
) {
    let chunk_frames = scratch.len() / 2;
    let mut remaining = frames;
    let mut chunks = bytes.chunks(chunk_frames * format.frame_bytes().max(1));
    while remaining > 0 {
        let count = remaining.min(chunk_frames);
        let written = match chunks.next() {
            Some(chunk) if !bytes.is_empty() => to_stereo(format, chunk, scratch),
            _ => {
                scratch[..count * 2].fill(0.0);
                count
            }
        };
        sink.write(&scratch[..written * 2]);
        remaining -= count;
    }
}
