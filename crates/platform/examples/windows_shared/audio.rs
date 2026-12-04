//! Son des exemples T21 (jetable) : tonalités jouées (la « voix de
//! Disvoice » par ce processus, un témoin par un autre processus), bouclage
//! WASAPI par processus ou de toute la sortie, et analyse par fréquence
//! (Goertzel, comme en T20).
//!
//! Le bouclage par processus (`ActivateAudioInterfaceAsync` sur
//! `VAD\Process_Loopback`) demande la build 20348 (Windows 11, Server
//! 2022) ; le bouclage de toute la sortie (contrôle positif) marche partout.

#![allow(dead_code)]

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use anyhow::{Context as _, bail};
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVE_FORMAT_PCM, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, IUnknown, Interface as _};

use crate::measure::ComGuard;

pub const SELF_HZ: f64 = 1234.0;
pub const OTHER_HZ: f64 = 777.0;
/// Écart des fréquences de référence (bruit de fond local).
const REF_OFFSET_HZ: f64 = 37.0;
/// Une tonalité est « présente » si elle dépasse ses voisines de 20 dB…
pub const PRESENT_CONTRAST_DB: f64 = 20.0;
/// … et −80 dBFS.
const PRESENT_FLOOR_DB: f64 = -80.0;
/// Fréquence du son capturé (format demandé à `Initialize`).
pub const CAPTURE_RATE: u32 = 48_000;

fn db(amplitude: f64) -> f64 {
    20.0 * amplitude.max(1e-12).log10()
}

#[derive(Clone, Copy)]
struct Goertzel {
    coeff: f64,
    s1: f64,
    s2: f64,
}

impl Goertzel {
    fn new(freq: f64, rate: f64) -> Self {
        Self {
            coeff: 2.0 * (2.0 * std::f64::consts::PI * freq / rate).cos(),
            s1: 0.0,
            s2: 0.0,
        }
    }

    fn push(&mut self, x: f64) {
        let s0 = x + self.coeff * self.s1 - self.s2;
        self.s2 = self.s1;
        self.s1 = s0;
    }

    fn take_amplitude(&mut self, n: usize) -> f64 {
        let power = self.s1 * self.s1 + self.s2 * self.s2 - self.coeff * self.s1 * self.s2;
        self.s1 = 0.0;
        self.s2 = 0.0;
        2.0 * power.max(0.0).sqrt() / n as f64
    }
}

/// Bilan d'une seconde de son capturé.
#[derive(Clone, Copy, Debug)]
pub struct Second {
    pub rms_db: f64,
    pub self_db: f64,
    pub self_contrast_db: f64,
    pub other_db: f64,
    pub other_contrast_db: f64,
}

impl Second {
    pub fn self_present(&self) -> bool {
        self.self_contrast_db > PRESENT_CONTRAST_DB && self.self_db > PRESENT_FLOOR_DB
    }

    pub fn other_present(&self) -> bool {
        self.other_contrast_db > PRESENT_CONTRAST_DB && self.other_db > PRESENT_FLOOR_DB
    }
}

/// Analyse par fenêtres d'une seconde (mono).
pub struct Analyzer {
    window: usize,
    count: usize,
    sum_sq: f64,
    /// soi, soi − Δ, soi + Δ, autre, autre − Δ, autre + Δ.
    filters: [Goertzel; 6],
    pub seconds: Vec<Second>,
}

impl Analyzer {
    pub fn new(rate: f64) -> Self {
        let g = |f| Goertzel::new(f, rate);
        Self {
            window: rate as usize,
            count: 0,
            sum_sq: 0.0,
            filters: [
                g(SELF_HZ),
                g(SELF_HZ - REF_OFFSET_HZ),
                g(SELF_HZ + REF_OFFSET_HZ),
                g(OTHER_HZ),
                g(OTHER_HZ - REF_OFFSET_HZ),
                g(OTHER_HZ + REF_OFFSET_HZ),
            ],
            seconds: Vec::new(),
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            let x = f64::from(x);
            self.sum_sq += x * x;
            for f in &mut self.filters {
                f.push(x);
            }
            self.count += 1;
            if self.count == self.window {
                self.close();
            }
        }
    }

    fn close(&mut self) {
        let n = self.count;
        let a: Vec<f64> = self
            .filters
            .iter_mut()
            .map(|f| f.take_amplitude(n))
            .collect();
        let rms = (self.sum_sq / n as f64).sqrt();
        let self_ref = (a[1] + a[2]) / 2.0;
        let other_ref = (a[4] + a[5]) / 2.0;
        self.seconds.push(Second {
            rms_db: db(rms),
            self_db: db(a[0]),
            self_contrast_db: db(a[0]) - db(self_ref),
            other_db: db(a[3]),
            other_contrast_db: db(a[3]) - db(other_ref),
        });
        self.count = 0;
        self.sum_sq = 0.0;
    }
}

/// Tonalité jouée sur la sortie par défaut (cpal, WASAPI partagé). Le
/// rappel n'alloue rien et ne prend aucun verrou.
pub fn play_tone(
    freq: f64,
    level_db: f64,
    frames_played: Arc<AtomicU64>,
) -> anyhow::Result<cpal::Stream> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow::anyhow!("pas de sortie audio"))?;
    let config = device.default_output_config()?;
    let rate = f64::from(config.sample_rate());
    let channels = usize::from(config.channels());
    let amplitude = 10f64.powf(level_db / 20.0) as f32;
    let step = (2.0 * std::f64::consts::PI * freq / rate) as f32;
    let mut phase = 0.0f32;
    let stream = device.build_output_stream(
        config.into(),
        move |data: &mut [f32], _| {
            frames_played.fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
            for frame in data.chunks_mut(channels.max(1)) {
                let v = amplitude * phase.sin();
                phase = (phase + step) % (2.0 * std::f32::consts::PI);
                frame.fill(v);
            }
        },
        |error| eprintln!("sortie audio : {error}"),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

// ---------------------------------------------------------------------------
// Bouclage WASAPI
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loopback {
    /// Son de ce processus et de ses enfants seulement (une fenêtre).
    IncludeTree(u32),
    /// Tout le son sauf ce processus et ses enfants (un écran).
    ExcludeTree(u32),
    /// Toute la sortie par défaut (contrôle positif, sans exclusion).
    Endpoint,
}

impl Loopback {
    pub fn label(&self) -> String {
        match self {
            Loopback::IncludeTree(pid) => {
                format!("processus {pid} et ses enfants (INCLUDE_TARGET_PROCESS_TREE)")
            }
            Loopback::ExcludeTree(pid) => {
                format!("tout sauf le processus {pid} et ses enfants (EXCLUDE_TARGET_PROCESS_TREE)")
            }
            Loopback::Endpoint => {
                "toute la sortie par défaut, sans exclusion (contrôle positif)".into()
            }
        }
    }
}

#[derive(Default)]
pub struct AudioCounters {
    pub packets: AtomicU64,
    pub frames: AtomicU64,
    pub silent_packets: AtomicU64,
    pub discontinuities: AtomicU64,
    pub errors: AtomicU64,
}

#[windows_core::implement(IActivateAudioInterfaceCompletionHandler)]
struct Activation {
    done: Mutex<Option<mpsc::SyncSender<()>>>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for Activation_Impl {
    fn ActivateCompleted(
        &self,
        _operation: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows_core::Result<()> {
        if let Ok(mut done) = self.done.lock()
            && let Some(tx) = done.take()
        {
            let _ = tx.send(());
        }
        Ok(())
    }
}

/// Client audio du bouclage par processus.
fn activate_process_loopback(pid: u32, include: bool) -> anyhow::Result<IAudioClient> {
    // Sur le tas : si l'activation ne répond pas, ces deux valeurs sont
    // volontairement laissées en fuite (le système peut encore les lire).
    let params = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: if include {
                    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
                } else {
                    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
                },
            },
        },
    });
    // `ManuallyDrop` : `windows` 0.62.2 implémente `Drop for PROPVARIANT`
    // par `PropVariantClear`, qui libérerait `pBlobData` avec
    // `CoTaskMemFree` alors qu'il pointe sur le `Box` `params` (double
    // libération). Le PROPVARIANT n'est donc jamais « vidé » : seul le `Box`
    // qui le contient est libéré.
    let mut prop = Box::new(ManuallyDrop::new(PROPVARIANT::default()));
    // SAFETY: PROPVARIANT de type VT_BLOB qui pointe sur `params`, vivant
    // jusqu'à la fin de l'activation (on attend sa fin plus bas). Le blob
    // n'appartient pas au PROPVARIANT, et `ManuallyDrop` empêche
    // `PropVariantClear` de le libérer.
    unsafe {
        let inner = &mut *prop.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&*params as *const AUDIOCLIENT_ACTIVATION_PARAMS)
                .cast_mut()
                .cast(),
        };
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activation {
        done: Mutex::new(Some(tx)),
    }
    .into();
    // SAFETY: activation asynchrone ; le gestionnaire (agile, implémenté
    // par `#[implement]`) signale la fin ; `params` et `prop` vivent
    // jusqu'à la réponse, ou pour toujours si elle ne vient pas.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&**prop),
            &handler,
        )
        .context("ActivateAudioInterfaceAsync")?;
        if rx.recv_timeout(Duration::from_secs(5)).is_err() {
            Box::leak(params);
            Box::leak(prop);
            bail!("activation du bouclage par processus : pas de réponse en 5 s");
        }
        let mut result = HRESULT(0);
        let mut unknown: Option<IUnknown> = None;
        operation.GetActivateResult(&mut result, &mut unknown)?;
        result.ok().context("résultat de l'activation")?;
        let unknown = unknown.context("activation sans interface")?;
        Ok(unknown.cast()?)
    }
}

fn activate_endpoint() -> anyhow::Result<IAudioClient> {
    // SAFETY: énumérateur de périphériques puis activation du client audio
    // de la sortie par défaut.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        Ok(device.Activate::<IAudioClient>(CLSCTX_ALL, None)?)
    }
}

/// Lance la capture dans son propre fil (MTA). Rend une erreur si
/// l'activation ou l'initialisation échoue.
pub fn spawn_loopback(
    target: Loopback,
    analyzer: Arc<Mutex<Analyzer>>,
    counters: Arc<AudioCounters>,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<std::thread::JoinHandle<()>> {
    let (ready_tx, ready_rx) = mpsc::sync_channel::<anyhow::Result<()>>(1);
    let handle = std::thread::Builder::new()
        .name("bouclage audio".into())
        .spawn(move || {
            let _com = ComGuard::mta();
            let started = (|| -> anyhow::Result<(IAudioClient, IAudioCaptureClient)> {
                let client = match target {
                    Loopback::IncludeTree(pid) => activate_process_loopback(pid, true)?,
                    Loopback::ExcludeTree(pid) => activate_process_loopback(pid, false)?,
                    Loopback::Endpoint => activate_endpoint()?,
                };
                let format = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_PCM as u16,
                    nChannels: 2,
                    nSamplesPerSec: CAPTURE_RATE,
                    nAvgBytesPerSec: CAPTURE_RATE * 4,
                    nBlockAlign: 4,
                    wBitsPerSample: 16,
                    cbSize: 0,
                };
                // Bouclage par processus : drapeaux du modèle de Microsoft
                // (« ApplicationLoopback »), sans AUTOCONVERTPCM ; le
                // périphérique virtuel accepte d'ordinaire le format PCM
                // demandé tel quel. Sortie entière : AUTOCONVERTPCM, car le
                // format de mixage (souvent float 32 bits) diffère de ce PCM
                // 16 bits et serait refusé sans conversion. L'autre jeu de
                // drapeaux est essayé si le premier est refusé.
                let plain = AUDCLNT_STREAMFLAGS_LOOPBACK;
                let convert = AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                let (first, second) = if target == Loopback::Endpoint {
                    (convert, plain)
                } else {
                    (plain, convert)
                };
                // SAFETY: format PCM complet ; tampon de 200 ms, mode partagé.
                unsafe {
                    if let Err(e) = client.Initialize(AUDCLNT_SHAREMODE_SHARED, first, 2_000_000, 0, &format, None) {
                        eprintln!("IAudioClient::Initialize ({first:#x}) refusé ({e}) : nouvel essai ({second:#x})");
                        client
                            .Initialize(AUDCLNT_SHAREMODE_SHARED, second, 2_000_000, 0, &format, None)
                            .context("IAudioClient::Initialize")?;
                    }
                    let capture: IAudioCaptureClient = client.GetService()?;
                    client.Start().context("IAudioClient::Start")?;
                    Ok((client, capture))
                }
            })();
            let (client, capture) = match started {
                Ok(v) => {
                    let _ = ready_tx.send(Ok(()));
                    v
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let mut mono: Vec<f32> = Vec::with_capacity(CAPTURE_RATE as usize);
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
                if let Err(e) = drain(&capture, &mut mono, &analyzer, &counters) {
                    counters.errors.fetch_add(1, Ordering::Relaxed);
                    if counters.errors.load(Ordering::Relaxed) <= 3 {
                        eprintln!("bouclage audio : {e:#}");
                    }
                }
            }
            // SAFETY: arrêt du flux démarré plus haut.
            let _ = unsafe { client.Stop() };
        })?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(handle),
        Ok(Err(e)) => Err(e),
        Err(_) => bail!("le fil de bouclage audio s'est arrêté au démarrage"),
    }
}

/// Lit tous les paquets disponibles et les passe à l'analyse (mono).
fn drain(
    capture: &IAudioCaptureClient,
    mono: &mut Vec<f32>,
    analyzer: &Mutex<Analyzer>,
    counters: &AudioCounters,
) -> anyhow::Result<()> {
    loop {
        // SAFETY: paquets lus puis rendus (`ReleaseBuffer`) dans l'ordre ;
        // chaque trame fait 4 octets (2 canaux × 16 bits, format imposé).
        unsafe {
            let size = capture.GetNextPacketSize()?;
            if size == 0 {
                return Ok(());
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            mono.clear();
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                counters.silent_packets.fetch_add(1, Ordering::Relaxed);
                mono.resize(frames as usize, 0.0);
            } else {
                let samples = std::slice::from_raw_parts(data.cast::<i16>(), frames as usize * 2);
                mono.extend(
                    samples
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|lr| (f32::from(lr[0]) + f32::from(lr[1])) / (2.0 * 32768.0)),
                );
            }
            if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                counters.discontinuities.fetch_add(1, Ordering::Relaxed);
            }
            capture.ReleaseBuffer(frames)?;
            counters.packets.fetch_add(1, Ordering::Relaxed);
            counters
                .frames
                .fetch_add(u64::from(frames), Ordering::Relaxed);
            if let Ok(mut a) = analyzer.lock() {
                a.push(mono);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Processus témoin (tonalité « autre application »)
// ---------------------------------------------------------------------------

/// Fichier où le témoin écrit les trames qu'il a jouées.
pub fn witness_file(parent_pid: u32) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("disvoice_t21_witness_{parent_pid}.txt"))
}

/// Supprime le fichier du témoin (fin de la capture) ; absent : rien à faire.
pub fn remove_witness_file(parent_pid: u32) {
    let path = witness_file(parent_pid);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => eprintln!("suppression de {} : {e}", path.display()),
    }
}

/// Trames jouées par le témoin, lues dans son fichier.
pub fn witness_frames(parent_pid: u32) -> Option<u64> {
    std::fs::read_to_string(witness_file(parent_pid))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Corps du processus témoin : joue `hz` jusqu'à `seconds` ou jusqu'à la
/// fin du processus `parent_pid`.
pub fn run_witness(
    hz: f64,
    level_db: f64,
    seconds: u64,
    parent_pid: Option<u32>,
) -> anyhow::Result<()> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    let frames = Arc::new(AtomicU64::new(0));
    let _stream = play_tone(hz, level_db, frames.clone())?;
    println!(
        "témoin : tonalité de {hz} Hz à {level_db} dBFS (pid {}).",
        std::process::id()
    );
    // SAFETY: handle de synchronisation sur le processus parent, fermé à
    // la fin ; `None` si le parent n'est pas lisible.
    let parent =
        parent_pid.and_then(|pid| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok());
    let file = parent_pid.map(witness_file);
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(500));
        // Parent terminé : il a lu le compte (ou ne le lira plus).
        // SAFETY: attente nulle sur un handle valide.
        if let Some(h) = parent
            && unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0
        {
            break;
        }
        if let Some(path) = &file {
            let _ = std::fs::write(path, frames.load(Ordering::Relaxed).to_string());
        }
    }
    // Fichier supprimé à toute sortie (parent fini, délai écoulé, parent
    // illisible) : le parent le supprime aussi après lecture, mais une
    // écriture de ce fil a pu suivre. Le délai (`--duration` + 120 s) laisse
    // au parent le temps de lire avant.
    if let Some(path) = &file {
        let _ = std::fs::remove_file(path);
    }
    if let Some(h) = parent {
        // SAFETY: handle ouvert plus haut.
        let _ = unsafe { CloseHandle(h) };
    }
    Ok(())
}

/// Lance le témoin hors de l'arbre de ce processus (sinon le mode
/// « exclure ce processus et ses enfants » l'exclurait aussi) : création par
/// WMI (`Win32_Process.Create`), dont le parent est le service WMI. Rend le
/// pid du témoin.
pub fn spawn_witness_outside_tree(hz: f64, level_db: f64, seconds: u64) -> anyhow::Result<u32> {
    let exe = std::env::current_exe()?;
    let exe = exe.display().to_string();
    anyhow::ensure!(
        !exe.contains('\''),
        "chemin de l'exe avec une apostrophe : lancer le témoin à la main"
    );
    let command_line = format!(
        "\"{exe}\" tone --hz {hz} --db {level_db} --seconds {seconds} --parent-pid {}",
        std::process::id()
    );
    let script = format!(
        "$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{{CommandLine='{command_line}'}}; \
         if ($r.ReturnValue -ne 0) {{ exit 1 }}; $r.ProcessId"
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .context("powershell introuvable")?;
    anyhow::ensure!(
        output.status.success(),
        "Win32_Process.Create a échoué : {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim()
        .lines()
        .last()
        .and_then(|l| l.trim().parse().ok())
        .context("pid du témoin illisible")
}
