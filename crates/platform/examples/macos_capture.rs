//! Prototype T20 (jetable, branche `proto/v1.2`) : partage d'écran macOS en
//! boucle locale, son compris.
//!
//! Chaîne : sélecteur du système (`SCContentSharingPicker`) → ScreenCaptureKit
//! (NV12 pleine échelle, curseur visible, son sans celui de ce processus) →
//! encodeur VideoToolbox H.264 sans images B → octets AVCC → décodeur →
//! affichage par `gpui::surface` (comme en T18).
//!
//! Mesures : images capturées / encodées / décodées / affichées, délai entre
//! l'horodatage de l'image capturée et le `render` qui l'affiche, processeur
//! du processus et des services du système.
//!
//! Son, mesuré plutôt qu'écouté : l'exemple joue lui-même une tonalité de
//! 1234 Hz (la « voix de Disvoice », qui ne doit jamais être capturée) et
//! lance `afplay` sur une tonalité de 777 Hz (une autre application). Le son
//! capturé est analysé seconde par seconde (Goertzel) : présence de chaque
//! tonalité et niveau global.
//! - écran : 777 Hz présente (témoin), 1234 Hz absente ;
//! - fenêtre (d'une application qui joue du son) : 777 Hz et 1234 Hz
//!   absentes, niveau global non nul.
//!
//! ```text
//! cargo run --release -p disvoice-platform --example macos_capture -- --duration 300
//! ```

#[cfg(target_os = "macos")]
#[path = "macos_shared/measure.rs"]
mod measure;
#[cfg(target_os = "macos")]
#[path = "macos_shared/vt.rs"]
mod vt;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_capture : prototype macOS seulement.");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(target_os = "macos")]
mod audio {
    //! Tonalités jouées et analyse du son capturé.

    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};

    pub const SELF_HZ: f64 = 1234.0;
    pub const OTHER_HZ: f64 = 777.0;
    /// Écart des fréquences de référence (bruit de fond local).
    const REF_OFFSET_HZ: f64 = 37.0;
    /// Une tonalité est « présente » si elle dépasse ses voisines de 20 dB.
    pub const PRESENT_CONTRAST_DB: f64 = 20.0;
    /// … et si elle dépasse −80 dBFS.
    const PRESENT_FLOOR_DB: f64 = -80.0;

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

        /// Amplitude de la sinusoïde sur `n` échantillons, puis remise à zéro.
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

    /// Analyse par fenêtres d'une seconde (un canal).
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

    /// Tonalité jouée par ce processus (sortie par défaut, cpal). Le rappel
    /// n'alloue rien et ne prend aucun verrou.
    pub fn play_self_tone(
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
        let step = (2.0 * std::f64::consts::PI * SELF_HZ / rate) as f32;
        let mut phase = 0.0f32;
        let stream = device.build_output_stream(
            config.into(),
            move |data: &mut [f32], _| {
                // Compteur atomique : ni allocation ni verrou.
                frames_played.fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
                for frame in data.chunks_mut(channels) {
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

    /// Écrit un WAV mono 16 bits de `seconds` secondes à `freq`.
    fn write_tone_wav(path: &std::path::Path, freq: f64, seconds: u32) -> std::io::Result<()> {
        let rate = 48_000u32;
        let n = rate * seconds;
        let mut bytes = Vec::with_capacity(44 + n as usize * 2);
        let data_len = n * 2;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..n {
            let v = (2.0 * std::f64::consts::PI * freq * f64::from(i) / f64::from(rate)).sin();
            bytes.extend_from_slice(&((v * 0.5 * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, bytes)
    }

    /// Joue la tonalité « autre application » par `afplay` (un autre
    /// processus) en boucle jusqu'à `stop`.
    pub fn spawn_other_tone(level_db: f64, stop: Arc<AtomicBool>) -> anyhow::Result<()> {
        let path = std::env::temp_dir().join("disvoice_t20_777hz.wav");
        write_tone_wav(&path, OTHER_HZ, 30)?;
        // Le fichier est à −6 dBFS ; `-v` règle le reste.
        let volume = 10f64.powf((level_db + 6.0) / 20.0);
        std::thread::Builder::new()
            .name("afplay".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let child = std::process::Command::new("afplay")
                        .arg("-v")
                        .arg(format!("{volume:.4}"))
                        .arg(&path)
                        .spawn();
                    let Ok(mut child) = child else {
                        eprintln!("afplay introuvable : pas de tonalité témoin");
                        return;
                    };
                    while !stop.load(Ordering::Relaxed) {
                        if let Ok(Some(_)) = child.try_wait() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                }
                // Rien ne reste dans $TMPDIR.
                let _ = std::fs::remove_file(&path);
            })?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use clap::{Parser, ValueEnum};
    use gpui::{
        App, AppContext as _, Application, AsyncApp, Bounds, Context, Entity, FocusHandle,
        InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render,
        Styled as _, Timer, Window, WindowBounds, WindowOptions, div, px, rgb, size,
    };
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    use objc2_core_media::{CMTime, CMTimeFlags};
    use objc2_core_video::{
        CVImageBuffer, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType,
        CVPixelBufferGetWidth, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    };
    use screencapturekit::cm::SCFrameStatus;
    use screencapturekit::content_sharing_picker::{
        SCContentSharingPicker, SCContentSharingPickerConfiguration, SCContentSharingPickerMode,
        SCPickerOutcome,
    };
    use screencapturekit::prelude::*;

    use crate::audio::{self, Analyzer};
    use crate::measure::{self, HelperSnapshot, Stats, host_ns, json_opt, json_str, text_opt};
    use crate::vt::{
        self, DecodeEvent, Decoder, EncodeEvent, EncodedFrame, Encoder, SendImage, SliceCounts,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum Source {
        /// Sélecteur du système (écran ou fenêtre).
        Picker,
        /// Écran principal, sans sélecteur (autorisation « Enregistrement de
        /// l'écran » nécessaire).
        MainDisplay,
    }

    /// Prototype T20 : partage d'écran macOS en boucle locale.
    #[derive(Parser, Debug, Clone)]
    struct Args {
        #[arg(long, value_enum, default_value_t = Source::Picker)]
        source: Source,
        /// Images par seconde (30 ou 60).
        #[arg(long, default_value_t = 30)]
        fps: u32,
        /// Durée de la mesure après le début de la capture, en secondes.
        #[arg(long, default_value_t = 300)]
        duration: u64,
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
        /// Débit moyen visé (défaut : 4000 à 30 i/s, 6000 à 60 i/s).
        #[arg(long)]
        bitrate_kbps: Option<u32>,
        /// Régulation ordinaire au lieu de la régulation faible latence.
        #[arg(long)]
        normal_rate_control: bool,
        /// Niveau de la tonalité jouée par ce processus (1234 Hz), en dBFS.
        #[arg(long, default_value_t = -24.0, allow_hyphen_values = true)]
        self_tone_db: f64,
        /// Niveau de la tonalité jouée par `afplay` (777 Hz), en dBFS.
        #[arg(long, default_value_t = -24.0, allow_hyphen_values = true)]
        other_tone_db: f64,
        /// Ni tonalité, ni capture du son.
        #[arg(long)]
        no_audio: bool,
        /// Partageur seul : capture → encodage, octets jetés. Ni décodage, ni
        /// affichage vidéo, ni tonalités, ni analyse du son (le son reste
        /// capturé : c'est le travail du partageur).
        #[arg(long)]
        sender_only: bool,
        /// Rythme passé à `minimumFrameInterval` (défaut : `--fps`). Un peu
        /// plus que `--fps` (ex. 31) pour voir si ScreenCaptureKit rend alors
        /// le rythme demandé.
        #[arg(long)]
        interval_fps: Option<f64>,
        /// Contrôle positif : ne pas exclure le son de ce processus (la
        /// tonalité de 1234 Hz doit alors être détectée).
        #[arg(long)]
        no_exclude: bool,
        /// Attente maximale d'un choix dans le sélecteur, en secondes.
        #[arg(long, default_value_t = 120)]
        picker_timeout: u64,
        /// Demande l'autorisation « Enregistrement de l'écran » si elle manque.
        #[arg(long)]
        request: bool,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    // -----------------------------------------------------------------------
    // État partagé
    // -----------------------------------------------------------------------

    #[derive(Default)]
    struct Counters {
        captured: AtomicU64,
        idle: AtomicU64,
        other_status: AtomicU64,
        no_image: AtomicU64,
        encode_errors: AtomicU64,
        encoded: AtomicU64,
        encoder_dropped: AtomicU64,
        bytes: AtomicU64,
        dts_differs: AtomicU64,
        decode_submit_errors: AtomicU64,
        decoded: AtomicU64,
        decode_failed: AtomicU64,
        displayed: AtomicU64,
        replaced_before_render: AtomicU64,
        /// Images décodées remplacées avant d'être prises par l'interface.
        mailbox_overwritten: AtomicU64,
        /// Images reçues dont la taille ou le format diffère de la demande.
        format_mismatch: AtomicU64,
        /// Échantillons de son capturés (pour vérifier la fréquence).
        audio_samples: AtomicU64,
        audio_buffers: AtomicU64,
        audio_bad_format: AtomicU64,
        slices: Mutex<SliceCounts>,
    }

    struct Shared {
        counters: Counters,
        /// Horodatage de capture (horloge de l'hôte, ns) par image.
        capture_ns: Vec<AtomicU64>,
        /// Arrivée dans notre rappel, par image.
        arrival_ns: Vec<AtomicU64>,
        /// Délais capture → `render` (ms).
        display_latency: Mutex<Vec<f64>>,
        /// Délais arrivée → `render` (ms), sans la part de ScreenCaptureKit.
        pipeline_latency: Mutex<Vec<f64>>,
        mailbox: Mutex<Option<(u64, SendImage)>>,
        analyzer: Mutex<Analyzer>,
        /// Premier écart de taille ou de format vu (texte).
        first_mismatch: Mutex<Option<String>>,
        /// Trames jouées par la tonalité de ce processus (preuve qu'elle sort).
        self_tone_frames: Arc<AtomicU64>,
        stop: AtomicBool,
    }

    impl Shared {
        fn slot(v: &[AtomicU64], id: u64) -> Option<&AtomicU64> {
            v.get(id as usize)
        }
    }

    fn cm_time_ns(t: &screencapturekit::cm::CMTime) -> Option<u64> {
        (t.timescale > 0 && t.flags & 1 == 1)
            .then(|| (i128::from(t.value) * 1_000_000_000 / i128::from(t.timescale)) as u64)
    }

    fn to_objc_time(t: &screencapturekit::cm::CMTime) -> CMTime {
        CMTime {
            value: t.value,
            timescale: t.timescale,
            flags: CMTimeFlags(t.flags),
            epoch: t.epoch,
        }
    }

    // -----------------------------------------------------------------------
    // Rappels de ScreenCaptureKit
    // -----------------------------------------------------------------------

    struct VideoHandler {
        shared: Arc<Shared>,
        encoder: Arc<Encoder>,
        next_id: AtomicU64,
        width: usize,
        height: usize,
    }

    impl SCStreamOutputTrait for VideoHandler {
        fn did_output_sample_buffer(&self, sample: CMSampleBuffer, _kind: SCStreamOutputType) {
            let arrival = host_ns();
            let c = &self.shared.counters;
            match sample.frame_status() {
                Some(SCFrameStatus::Complete) => {}
                Some(SCFrameStatus::Idle) => {
                    c.idle.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                _ => {
                    c.other_status.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
            let ptr = sample.image_buffer_ptr_borrowed();
            if ptr.is_null() {
                c.no_image.fetch_add(1, Ordering::Relaxed);
                return;
            }
            // SAFETY: tampon prêté (+0) valide tant que `sample` vit, donc
            // pendant tout l'appel à `encode` (qui le retient s'il le garde).
            let image = unsafe { &*(ptr as *const CVImageBuffer) };
            // Ce qui est reçu : 1920 × 1080 en NV12 pleine échelle attendus.
            let (w, h, format) = (
                CVPixelBufferGetWidth(image),
                CVPixelBufferGetHeight(image),
                CVPixelBufferGetPixelFormatType(image),
            );
            if (w, h, format)
                != (
                    self.width,
                    self.height,
                    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
                )
            {
                c.format_mismatch.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut first) = self.shared.first_mismatch.lock()
                    && first.is_none()
                {
                    *first = Some(format!(
                        "{w}x{h} format {:?}",
                        String::from_utf8_lossy(&format.to_be_bytes())
                    ));
                }
            }
            let pts = sample.presentation_timestamp();
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            c.captured.fetch_add(1, Ordering::Relaxed);
            if let Some(slot) = Shared::slot(&self.shared.capture_ns, id) {
                slot.store(cm_time_ns(&pts).unwrap_or(0), Ordering::Relaxed);
            }
            if let Some(slot) = Shared::slot(&self.shared.arrival_ns, id) {
                slot.store(arrival, Ordering::Relaxed);
            }
            if let Err(error) = self.encoder.encode(image, to_objc_time(&pts), id, id == 0) {
                c.encode_errors.fetch_add(1, Ordering::Relaxed);
                eprintln!("image {id} : {error:#}");
            }
        }
    }

    struct AudioHandler {
        shared: Arc<Shared>,
        /// Faux en mode partageur seul : on compte, on n'analyse pas.
        analyze: bool,
    }

    impl SCStreamOutputTrait for AudioHandler {
        fn did_output_sample_buffer(&self, sample: CMSampleBuffer, _kind: SCStreamOutputType) {
            let c = &self.shared.counters;
            c.audio_buffers.fetch_add(1, Ordering::Relaxed);
            let frames = sample.num_samples().max(0) as usize;
            let Ok(list) = sample.audio_buffer_list() else {
                c.audio_bad_format.fetch_add(1, Ordering::Relaxed);
                return;
            };
            // Flottants 32 bits non entrelacés : un tampon par canal. On
            // analyse le premier canal.
            let Some(buffer) = list.get(0) else {
                c.audio_bad_format.fetch_add(1, Ordering::Relaxed);
                return;
            };
            let data = buffer.data();
            if data.len() != frames * 4 {
                c.audio_bad_format.fetch_add(1, Ordering::Relaxed);
                return;
            }
            if !self.analyze {
                c.audio_samples.fetch_add(frames as u64, Ordering::Relaxed);
                return;
            }
            let samples: Vec<f32> = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_ne_bytes(*b))
                .collect();
            c.audio_samples.fetch_add(frames as u64, Ordering::Relaxed);
            if let Ok(mut analyzer) = self.shared.analyzer.lock() {
                analyzer.push(&samples);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Vue vidéo
    // -----------------------------------------------------------------------

    struct VideoView {
        current: Option<(u64, SendImage)>,
        last_rendered: Option<u64>,
        shared: Arc<Shared>,
        status: String,
        focus: FocusHandle,
        on_quit: Arc<dyn Fn(&mut App)>,
    }

    impl VideoView {
        fn push(&mut self, frame: (u64, SendImage), cx: &mut Context<Self>) {
            if let Some((old, _)) = self.current.replace(frame)
                && self.last_rendered != Some(old)
            {
                self.shared
                    .counters
                    .replaced_before_render
                    .fetch_add(1, Ordering::Relaxed);
            }
            cx.notify();
        }
    }

    impl Render for VideoView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let now = host_ns();
            let on_quit = self.on_quit.clone();
            let root = div()
                .size_full()
                .relative()
                .bg(rgb(0x000000))
                .track_focus(&self.focus)
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "escape" | "q") {
                        on_quit(cx);
                    }
                });
            let overlay = div()
                .absolute()
                .top_0()
                .left_0()
                .p_2()
                .bg(rgb(0x202020))
                .text_color(rgb(0xffffff))
                .text_sm()
                .child(self.status.clone());
            let Some((id, image)) = &self.current else {
                return root.child(overlay);
            };
            if self.last_rendered != Some(*id) {
                self.last_rendered = Some(*id);
                let s = &self.shared;
                s.counters.displayed.fetch_add(1, Ordering::Relaxed);
                let capture =
                    Shared::slot(&s.capture_ns, *id).map_or(0, |a| a.load(Ordering::Relaxed));
                let arrival =
                    Shared::slot(&s.arrival_ns, *id).map_or(0, |a| a.load(Ordering::Relaxed));
                if capture > 0
                    && now >= capture
                    && let Ok(mut v) = s.display_latency.lock()
                {
                    v.push((now - capture) as f64 / 1e6);
                }
                if arrival > 0
                    && now >= arrival
                    && let Ok(mut v) = s.pipeline_latency.lock()
                {
                    v.push((now - arrival) as f64 / 1e6);
                }
            }
            // `gpui::surface` attend un `core_video::CVPixelBuffer`.
            // SAFETY: même objet CF (CVPixelBufferRef) ; on prend une
            // référence de plus.
            let buffer = unsafe {
                use core_foundation::base::TCFType as _;
                core_video::pixel_buffer::CVPixelBuffer::wrap_under_get_rule(
                    objc2_core_foundation::CFRetained::as_ptr(&image.0)
                        .as_ptr()
                        .cast(),
                )
            };
            root.child(
                gpui::surface(buffer)
                    .object_fit(ObjectFit::Contain)
                    .size_full(),
            )
            .child(overlay)
        }
    }

    // -----------------------------------------------------------------------
    // Déroulé
    // -----------------------------------------------------------------------

    struct Run {
        args: Args,
        shared: Arc<Shared>,
        stream: Option<SCStream>,
        encoder: Option<Arc<Encoder>>,
        decoder_tx: Option<mpsc::Sender<EncodedFrame>>,
        decoder_done: Option<mpsc::Receiver<(Option<bool>, u32)>>,
        encoder_hw: Option<bool>,
        tone: Option<cpal::Stream>,
        tone_stop: Arc<AtomicBool>,
        source_text: String,
        source_kind: &'static str,
        started: Option<Instant>,
        cpu_start: Option<Duration>,
        helpers_before: Option<HelperSnapshot>,
        scale: Option<f64>,
        not_measured: Option<String>,
        finished: bool,
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        anyhow::ensure!(args.fps == 30 || args.fps == 60, "--fps : 30 ou 60");
        let mut permission = CGPreflightScreenCaptureAccess();
        println!(
            "autorisation « Enregistrement de l'écran » du processus responsable : {}",
            if permission {
                "accordée"
            } else {
                "NON accordée"
            }
        );
        if !permission && args.request {
            permission = CGRequestScreenCaptureAccess();
            println!("demande faite ; réponse immédiate du système : {permission}");
        }
        if !permission && args.source == Source::MainDisplay {
            let reason = "Enregistrement de l'écran non accordé (relancer avec --request, ou passer par le sélecteur)";
            println!("non mesuré : {reason}");
            not_measured_json(&args, reason, permission);
            return Ok(());
        }
        let capacity = (args.duration as usize + 30) * args.fps as usize;
        let shared = Arc::new(Shared {
            counters: Counters::default(),
            capture_ns: (0..capacity).map(|_| AtomicU64::new(0)).collect(),
            arrival_ns: (0..capacity).map(|_| AtomicU64::new(0)).collect(),
            display_latency: Mutex::new(Vec::with_capacity(capacity)),
            pipeline_latency: Mutex::new(Vec::with_capacity(capacity)),
            mailbox: Mutex::new(None),
            analyzer: Mutex::new(Analyzer::new(48_000.0)),
            self_tone_frames: Arc::new(AtomicU64::new(0)),
            first_mismatch: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let run = Arc::new(Mutex::new(Run {
            args: args.clone(),
            shared: shared.clone(),
            stream: None,
            encoder: None,
            decoder_tx: None,
            decoder_done: None,
            encoder_hw: None,
            tone: None,
            tone_stop: Arc::new(AtomicBool::new(false)),
            source_text: String::new(),
            source_kind: "",
            started: None,
            cpu_start: None,
            helpers_before: None,
            scale: measure::rusage_scale(),
            not_measured: None,
            finished: false,
        }));
        Application::new().run(move |cx| {
            if let Err(error) = start(run.clone(), cx) {
                eprintln!("démarrage : {error:#}");
                if let Ok(mut r) = run.lock() {
                    r.not_measured = Some(format!("{error:#}"));
                }
                finish(&run, "erreur au démarrage", cx);
            }
        });
        Ok(())
    }

    fn not_measured_json(args: &Args, reason: &str, permission: bool) {
        let json = format!(
            "{{\"test\":\"capture\",\"machine\":{},\"measured\":false,\"reason\":{},\"permission_screen\":{permission}}}",
            json_str(&measure::machine()),
            json_str(reason)
        );
        measure::emit_json("T20", &json, args.out.as_deref());
    }

    enum Picked {
        Filter(SCContentFilter, String, &'static str),
        Failed(String),
    }

    fn start(run: Arc<Mutex<Run>>, cx: &mut App) -> anyhow::Result<()> {
        let (args, shared) = {
            let r = run.lock().map_err(|_| anyhow::anyhow!("verrou"))?;
            (r.args.clone(), r.shared.clone())
        };
        let on_quit: Arc<dyn Fn(&mut App)> = {
            let run = run.clone();
            Arc::new(move |cx: &mut App| finish(&run, "interrompue", cx))
        };
        // Partageur seul sur l'écran principal : aucune fenêtre et pas
        // d'activation, pour ne pas faire quitter au système l'espace plein
        // écran qu'on capture (le sélecteur, lui, a besoin de l'application).
        let headless = args.sender_only && args.source == Source::MainDisplay;
        let video = if headless {
            None
        } else {
            let (win_w, win_h) = if args.sender_only {
                (640., 120.)
            } else {
                (720., 405.)
            };
            // Boucle complète : vue en haut à droite de l'écran principal, pour
            // laisser la gauche à un contenu qui bouge (`macos_mire --window`).
            let bounds = match cx.primary_display() {
                Some(display) if !args.sender_only => {
                    let screen = display.bounds();
                    Bounds::new(
                        gpui::point(
                            screen.origin.x + screen.size.width - px(win_w),
                            screen.origin.y,
                        ),
                        size(px(win_w), px(win_h)),
                    )
                }
                _ => Bounds::centered(None, size(px(win_w), px(win_h)), cx),
            };
            let handle = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            {
                let shared = shared.clone();
                let on_quit = on_quit.clone();
                move |window, cx| {
                    cx.new(|cx| {
                        let focus = cx.focus_handle();
                        focus.focus(window);
                        VideoView {
                            current: None,
                            last_rendered: None,
                            shared,
                            status: "T20 : choisissez un écran ou une fenêtre dans le sélecteur du système.".into(),
                            focus,
                            on_quit,
                        }
                    })
                }
            },
        )?;
            let video: Entity<VideoView> = handle
                .entity(cx)
                .map_err(|e| anyhow::anyhow!("fenêtre : {e}"))?;
            {
                let on_quit = on_quit.clone();
                cx.on_window_closed(move |cx| on_quit(cx)).detach();
            }
            cx.activate(true);
            Some(video)
        };

        // Choix de la source.
        let (picked_tx, picked_rx) = async_channel::bounded::<Picked>(1);
        match args.source {
            Source::MainDisplay => {
                let picked = SCShareableContent::get()
                    .map_err(|e| format!("SCShareableContent : {e}"))
                    .and_then(|content| {
                        let display = content
                            .displays()
                            .into_iter()
                            .next()
                            .ok_or_else(|| "aucun écran".to_string())?;
                        let text = format!("écran {}", display.display_id());
                        SCContentFilter::create()
                            .with_display(&display)
                            .with_excluding_windows(&[])
                            .build()
                            .map(|f| Picked::Filter(f, text, "display"))
                            .map_err(|e| format!("filtre : {e}"))
                    })
                    .unwrap_or_else(Picked::Failed);
                let _ = picked_tx.try_send(picked);
            }
            Source::Picker => {
                let mut config = SCContentSharingPickerConfiguration::new()
                    .map_err(|e| anyhow::anyhow!("sélecteur : {e}"))?;
                config.set_allowed_picker_modes(&[
                    SCContentSharingPickerMode::SingleDisplay,
                    SCContentSharingPickerMode::SingleWindow,
                ]);
                println!("sélecteur du système ouvert : choisissez un écran ou une fenêtre.");
                SCContentSharingPicker::show(&config, move |outcome| {
                    let picked = match outcome {
                        SCPickerOutcome::Picked(result) => {
                            let windows = result.windows();
                            let (text, kind) = match windows.first() {
                                Some(w) => (
                                    format!(
                                        "fenêtre « {} » de {}",
                                        w.title().unwrap_or_default(),
                                        w.owning_application()
                                            .map(|a| a.application_name())
                                            .unwrap_or_else(|| "?".into())
                                    ),
                                    "window",
                                ),
                                None => (
                                    format!(
                                        "écran {:?}",
                                        result.displays().first().map(|d| d.display_id())
                                    ),
                                    "display",
                                ),
                            };
                            Picked::Filter(result.filter(), text, kind)
                        }
                        SCPickerOutcome::Cancelled => Picked::Failed("sélecteur annulé".into()),
                        SCPickerOutcome::Error(e) => Picked::Failed(format!("sélecteur : {e}")),
                    };
                    let _ = picked_tx.try_send(picked);
                });
            }
        }

        // Attente du choix, puis démarrage de la chaîne.
        let picker_timeout = Duration::from_secs(args.picker_timeout);
        cx.spawn({
            let run = run.clone();
            let video = video.clone();
            async move |cx: &mut AsyncApp| {
                let timeout = async {
                    Timer::after(picker_timeout).await;
                    Picked::Failed(format!(
                        "aucun choix dans le sélecteur en {} s",
                        picker_timeout.as_secs()
                    ))
                };
                let picked = futures_select(picked_rx.recv(), timeout).await;
                let _ = cx.update(|cx| match picked {
                    Picked::Filter(filter, text, kind) => {
                        if let Err(error) =
                            start_pipeline(&run, filter, text, kind, video.clone(), cx)
                        {
                            if let Ok(mut r) = run.lock() {
                                r.not_measured = Some(format!("{error:#}"));
                            }
                            finish(&run, "erreur au démarrage de la capture", cx);
                        }
                    }
                    Picked::Failed(reason) => {
                        println!("non mesuré : {reason}");
                        if let Ok(mut r) = run.lock() {
                            r.not_measured = Some(reason);
                        }
                        finish(&run, "pas de source", cx);
                    }
                });
            }
        })
        .detach();
        Ok(())
    }

    /// Premier des deux futurs (choix du sélecteur ou délai dépassé).
    async fn futures_select<A, B>(a: A, b: B) -> Picked
    where
        A: std::future::Future<Output = Result<Picked, async_channel::RecvError>>,
        B: std::future::Future<Output = Picked>,
    {
        use std::pin::pin;
        use std::task::Poll;
        let mut a = pin!(a);
        let mut b = pin!(b);
        std::future::poll_fn(|cx| {
            if let Poll::Ready(r) = a.as_mut().poll(cx) {
                return Poll::Ready(r.unwrap_or_else(|_| Picked::Failed("canal fermé".into())));
            }
            b.as_mut().poll(cx)
        })
        .await
    }

    fn start_pipeline(
        run: &Arc<Mutex<Run>>,
        filter: SCContentFilter,
        text: String,
        kind: &'static str,
        video: Option<Entity<VideoView>>,
        cx: &mut App,
    ) -> anyhow::Result<()> {
        let mut r = run.lock().map_err(|_| anyhow::anyhow!("verrou"))?;
        let args = r.args.clone();
        let shared = r.shared.clone();
        println!("source : {text}");
        r.source_text = text;
        r.source_kind = kind;
        let bitrate_bps = args
            .bitrate_kbps
            .unwrap_or(if args.fps == 60 { 6000 } else { 4000 })
            * 1000;

        // Décodeur et retour vers l'affichage.
        let (tx, rx) = mpsc::channel::<EncodedFrame>();
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let dec_shared = shared.clone();
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        r.decoder_done = (!args.sender_only).then_some(done_rx);
        // Partageur seul : pas de décodeur, les octets encodés sont jetés.
        let decoder_rx = (!args.sender_only).then_some(rx);
        if let Some(rx) = decoder_rx {
            std::thread::Builder::new()
                .name("décodeur".into())
                .spawn(move || {
                    let sink_shared = dec_shared.clone();
                    let mut decoder = Decoder::new(Box::new(move |event: DecodeEvent| {
                        let c = &sink_shared.counters;
                        match event.image {
                            Some(image) => {
                                c.decoded.fetch_add(1, Ordering::Relaxed);
                                if let Ok(mut slot) = sink_shared.mailbox.lock()
                                    && slot.replace((event.id, image)).is_some()
                                {
                                    c.mailbox_overwritten.fetch_add(1, Ordering::Relaxed);
                                }
                                let _ = wake_tx.try_send(());
                            }
                            None => {
                                c.decode_failed.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }));
                    while let Ok(frame) = rx.recv() {
                        if let Err(error) = decoder.decode(&frame) {
                            dec_shared
                                .counters
                                .decode_submit_errors
                                .fetch_add(1, Ordering::Relaxed);
                            eprintln!("{error:#}");
                        }
                    }
                    decoder.flush();
                    let _ = done_tx.send((decoder.hardware, decoder.sessions_created));
                })?;
        }

        let enc_shared = shared.clone();
        let enc_tx = Mutex::new(tx.clone());
        let sender_only = args.sender_only;
        let encoder = Arc::new(Encoder::new(
            vt::EncoderConfig {
                width: args.width as i32,
                height: args.height as i32,
                fps: args.fps,
                bitrate_bps,
                low_latency: !args.normal_rate_control,
            },
            Box::new(move |event| {
                let c = &enc_shared.counters;
                match event {
                    EncodeEvent::Dropped { .. } => {
                        c.encoder_dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    EncodeEvent::Frame(frame) => {
                        c.encoded.fetch_add(1, Ordering::Relaxed);
                        c.bytes
                            .fetch_add(frame.data.len() as u64, Ordering::Relaxed);
                        if frame.dts_differs {
                            c.dts_differs.fetch_add(1, Ordering::Relaxed);
                        }
                        if let Ok(mut s) = c.slices.lock() {
                            s.add(&frame.slices);
                        }
                        if !sender_only && let Ok(tx) = enc_tx.lock() {
                            let _ = tx.send(frame);
                        }
                    }
                }
            }),
        )?);
        r.decoder_tx = Some(tx);
        r.encoder_hw = encoder.hardware;
        r.encoder = Some(encoder.clone());

        // Flux ScreenCaptureKit.
        let interval_fps = args.interval_fps.unwrap_or(f64::from(args.fps));
        let interval = vt::CMTime_make((1_000_000.0 / interval_fps).round() as i64, 1_000_000);
        let mut config = SCStreamConfiguration::new()
            .with_width(args.width)
            .with_height(args.height)
            .with_pixel_format(PixelFormat::YCbCr_420f)
            .with_shows_cursor(true)
            .with_queue_depth(5)
            .with_minimum_frame_interval(&screencapturekit::cm::CMTime {
                value: interval.value,
                timescale: interval.timescale,
                flags: interval.flags.0,
                epoch: interval.epoch,
            });
        if !args.no_audio {
            config = config
                .with_captures_audio(true)
                .with_excludes_current_process_audio(!args.no_exclude)
                .with_sample_rate(48_000)
                .with_channel_count(2);
        }
        let mut stream =
            SCStream::new(&filter, &config).map_err(|e| anyhow::anyhow!("SCStream : {e}"))?;
        stream
            .add_output_handler(
                VideoHandler {
                    shared: shared.clone(),
                    encoder,
                    next_id: AtomicU64::new(0),
                    width: args.width as usize,
                    height: args.height as usize,
                },
                SCStreamOutputType::Screen,
            )
            .map_err(|e| anyhow::anyhow!("sortie vidéo : {e}"))?;
        if !args.no_audio {
            stream
                .add_output_handler(
                    AudioHandler {
                        shared: shared.clone(),
                        analyze: !args.sender_only,
                    },
                    SCStreamOutputType::Audio,
                )
                .map_err(|e| anyhow::anyhow!("sortie son : {e}"))?;
            if !args.sender_only {
                match audio::play_self_tone(args.self_tone_db, shared.self_tone_frames.clone()) {
                    Ok(tone) => r.tone = Some(tone),
                    Err(error) => eprintln!("tonalité de ce processus impossible : {error:#}"),
                }
                if let Err(error) = audio::spawn_other_tone(args.other_tone_db, r.tone_stop.clone())
                {
                    eprintln!("tonalité témoin impossible : {error:#}");
                }
            }
        }

        let helpers_before = HelperSnapshot::take();
        let cpu_start = measure::process_cpu_time();
        let started_at = Instant::now();
        // Capture refusée : `started` reste vide, le résultat sera « non
        // mesuré ».
        stream
            .start_capture()
            .map_err(|e| anyhow::anyhow!("démarrage de la capture refusé : {e}"))?;
        r.helpers_before = Some(helpers_before);
        r.cpu_start = cpu_start;
        r.started = Some(started_at);
        r.stream = Some(stream);
        drop(r);

        // Images décodées → vue.
        if let Some(video) = video.clone() {
            let shared = shared.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                while wake_rx.recv().await.is_ok() {
                    let frame = shared.mailbox.lock().ok().and_then(|mut s| s.take());
                    if let Some(frame) = frame
                        && video.update(cx, |v, cx| v.push(frame, cx)).is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }

        // Bandeau mis à jour chaque seconde, puis fin de la mesure.
        let duration = Duration::from_secs(args.duration);
        let started = Instant::now();
        cx.spawn({
            let run = run.clone();
            async move |cx: &mut AsyncApp| {
                while started.elapsed() < duration {
                    Timer::after(Duration::from_secs(1)).await;
                    let status =
                        status_line(&shared, started.elapsed().as_secs(), duration.as_secs());
                    match &video {
                        Some(video) => {
                            if video
                                .update(cx, |v, cx| {
                                    v.status = status;
                                    cx.notify();
                                })
                                .is_err()
                            {
                                return;
                            }
                        }
                        None => {
                            if started.elapsed().as_secs().is_multiple_of(30) {
                                eprintln!("{status}");
                            }
                        }
                    }
                }
                let _ = cx.update(|cx| finish(&run, "durée écoulée", cx));
            }
        })
        .detach();
        Ok(())
    }

    fn status_line(shared: &Shared, elapsed: u64, total: u64) -> String {
        let c = &shared.counters;
        let l = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let last_latency = shared
            .display_latency
            .lock()
            .ok()
            .and_then(|v| v.last().copied())
            .unwrap_or(f64::NAN);
        let last_second = shared
            .analyzer
            .lock()
            .ok()
            .and_then(|a| a.seconds.last().copied());
        let audio = last_second.map_or("son : —".to_string(), |s| {
            format!(
                "son {:.0} dBFS, 1234 Hz {}, 777 Hz {}",
                s.rms_db,
                if s.self_present() {
                    "PRÉSENTE"
                } else {
                    "absente"
                },
                if s.other_present() {
                    "présente"
                } else {
                    "absente"
                }
            )
        });
        format!(
            "{elapsed}/{total} s — capturées {} (inchangées {}), encodées {}, décodées {}, affichées {} — délai {last_latency:.0} ms — {audio}",
            l(&c.captured),
            l(&c.idle),
            l(&c.encoded),
            l(&c.decoded),
            l(&c.displayed)
        )
    }

    fn finish(run: &Arc<Mutex<Run>>, reason: &str, cx: &mut App) {
        let Ok(mut r) = run.lock() else { return };
        if r.finished {
            return;
        }
        r.finished = true;
        let elapsed = r.started.map(|s| s.elapsed().as_secs_f64());
        let cpu_end = measure::process_cpu_time();
        let helpers_after = HelperSnapshot::take();
        r.shared.stop.store(true, Ordering::Relaxed);
        if let Some(stream) = r.stream.take() {
            let _ = stream.stop_capture();
        }
        r.tone_stop.store(true, Ordering::Relaxed);
        r.tone.take();
        if let Some(encoder) = r.encoder.take() {
            encoder.flush();
        }
        r.decoder_tx.take();
        // Le décodeur finit quand l'encodeur (et son canal) est libéré ; on
        // ne l'attend pas plus de 3 s.
        let decoder = r
            .decoder_done
            .take()
            .and_then(|rx| rx.recv_timeout(Duration::from_secs(3)).ok());
        if let Some(reason_nm) = &r.not_measured {
            let reason_nm = reason_nm.clone();
            let args = r.args.clone();
            drop(r);
            not_measured_json(&args, &reason_nm, CGPreflightScreenCaptureAccess());
            cx.quit();
            return;
        }
        let elapsed = elapsed.unwrap_or(0.0);
        let cpu = r
            .cpu_start
            .zip(cpu_end)
            .map(|(a, b)| b.saturating_sub(a).as_secs_f64());
        let helpers = r
            .helpers_before
            .as_ref()
            .zip(r.scale)
            .map(|(before, scale)| measure::helper_cpu(before, &helpers_after, scale));
        report(&r, reason, elapsed, cpu, helpers, decoder);
        drop(r);
        cx.quit();
    }

    /// Verdict automatique du son selon la source.
    fn audio_verdict(
        kind: &str,
        no_exclude: bool,
        tone_frames: u64,
        seconds: usize,
        self_present: usize,
        other_present: usize,
        with_sound: usize,
    ) -> String {
        if seconds == 0 {
            return "non mesuré (aucun son analysé)".into();
        }
        if tone_frames == 0 {
            return "non mesuré (la tonalité de ce processus n'a pas été jouée)".into();
        }
        let most = |n: usize| n * 10 >= seconds * 9;
        if no_exclude {
            return if most(self_present) {
                "contrôle positif réussi : sans exclusion, la tonalité de ce processus est détectée"
                    .into()
            } else {
                "contrôle positif ÉCHOUÉ : tonalité de ce processus non détectée même sans exclusion".into()
            };
        }
        match kind {
            "display" if self_present == 0 && most(other_present) => {
                "réussi : son du système capturé (témoin présent), voix de ce processus absente"
                    .into()
            }
            "display" if !most(other_present) => {
                "non concluant : témoin afplay absent du son d'écran".into()
            }
            "window" if self_present == 0 && other_present == 0 && most(with_sound) => {
                "réussi : son de l'application seule (témoin et voix absents, son présent)".into()
            }
            "window" if !most(with_sound) => {
                "non concluant : l'application choisie n'a pas joué de son pendant l'essai".into()
            }
            _ => format!(
                "ÉCHEC : voix de ce processus présente {self_present} s, témoin afplay présent {other_present} s"
            ),
        }
    }

    fn report(
        r: &Run,
        reason: &str,
        elapsed: f64,
        cpu: Option<f64>,
        helpers: Option<measure::HelperCpu>,
        decoder: Option<(Option<bool>, u32)>,
    ) {
        let s = &r.shared;
        let c = &s.counters;
        let l = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let captured = l(&c.captured);
        let encoded = l(&c.encoded);
        let decoded = l(&c.decoded);
        let displayed = l(&c.displayed);
        let display = Stats::of(
            &s.display_latency
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default(),
        );
        let pipeline = Stats::of(
            &s.pipeline_latency
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default(),
        );
        let under_150 = s
            .display_latency
            .lock()
            .map(|v| v.iter().filter(|&&ms| ms < 150.0).count())
            .unwrap_or(0);
        let slices = c.slices.lock().map(|v| *v).unwrap_or_default();
        let pct = |secs: f64| {
            if elapsed > 0.0 {
                secs / elapsed * 100.0
            } else {
                f64::NAN
            }
        };
        let cpu_pct = cpu.map(pct);
        let (helper_text, helper_json, helper_total) = match &helpers {
            Some((list, unreadable)) => (
                format!(
                    "{} ; non mesurés (autre utilisateur ou absents) : {}",
                    list.iter()
                        .map(|(n, v)| format!("{n} {:.2} %", pct(*v)))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if unreadable.is_empty() {
                        "aucun".into()
                    } else {
                        unreadable.join(", ")
                    }
                ),
                format!(
                    "{{{}}}",
                    list.iter()
                        .map(|(n, v)| format!("{}:{:.3}", json_str(n), pct(*v)))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                Some(pct(list.iter().map(|(_, v)| v).sum::<f64>())),
            ),
            None => ("non mesuré".into(), "null".into(), None),
        };
        let seconds = s
            .analyzer
            .lock()
            .map(|a| a.seconds.clone())
            .unwrap_or_default();
        let n_sec = seconds.len();
        let self_present = seconds.iter().filter(|x| x.self_present()).count();
        let other_present = seconds.iter().filter(|x| x.other_present()).count();
        let with_sound = seconds.iter().filter(|x| x.rms_db > -60.0).count();
        let mut rms: Vec<f64> = seconds.iter().map(|x| x.rms_db).collect();
        rms.sort_by(f64::total_cmp);
        let rms_median = measure::percentile(&rms, 50.0);
        let max_self_contrast = seconds
            .iter()
            .map(|x| x.self_contrast_db)
            .fold(f64::NAN, f64::max);
        let (dec_hw, dec_sessions) = decoder.unwrap_or((None, 0));
        let enc_hw = r.encoder_hw;
        let machine = measure::machine();
        let fps_captured = captured as f64 / elapsed.max(1e-9);
        let fps_displayed = displayed as f64 / elapsed.max(1e-9);
        // ScreenCaptureKit n'envoie une image complète que si l'écran a
        // changé : complètes + inchangées doit valoir le rythme demandé.
        let expected = (elapsed * f64::from(r.args.fps)).round() as u64;
        let delivered = captured + l(&c.idle);
        let total_cpu = cpu_pct.zip(helper_total).map(|(a, b)| a + b);
        let audio_rate = l(&c.audio_samples) as f64 / elapsed.max(1e-9);
        let tone_frames = l(&s.self_tone_frames);
        let verdict = if r.args.sender_only {
            "non analysé (partageur seul : son capturé et compté, sans analyse)".to_string()
        } else {
            audio_verdict(
                r.source_kind,
                r.args.no_exclude,
                tone_frames,
                n_sec,
                self_present,
                other_present,
                with_sound,
            )
        };
        let mode = if r.args.sender_only {
            "partageur seul"
        } else {
            "boucle complète"
        };
        let interval_fps = r.args.interval_fps.unwrap_or(f64::from(r.args.fps));
        let mismatch = s.first_mismatch.lock().ok().and_then(|m| m.clone());

        println!();
        println!(
            "=== T20 macos_capture : {mode}, {}x{} à {} i/s (minimumFrameInterval 1/{interval_fps}), source {} ({}) ===",
            r.args.width, r.args.height, r.args.fps, r.source_text, r.source_kind
        );
        println!(
            "tampons reçus hors {}x{} NV12 pleine échelle : {} (premier : {})",
            r.args.width,
            r.args.height,
            l(&c.format_mismatch),
            mismatch.as_deref().unwrap_or("aucun")
        );
        println!("machine : {machine} (critère de processeur prévu pour un M1)");
        println!(
            "fin : {reason}, durée {elapsed:.1} s (demandée {} s)",
            r.args.duration
        );
        println!(
            "images capturées {captured} ({fps_captured:.2} i/s ; inchangées non envoyées {}, autres états {}, sans image {}), encodées {encoded} (perdues par l'encodeur {}, erreurs {}), décodées {decoded} (échecs {}, erreurs {}), affichées {displayed} ({fps_displayed:.2} i/s ; remplacées avant affichage {})",
            l(&c.idle),
            l(&c.other_status),
            l(&c.no_image),
            l(&c.encoder_dropped),
            l(&c.encode_errors),
            l(&c.decode_failed),
            l(&c.decode_submit_errors),
            l(&c.replaced_before_render)
        );
        println!(
            "rythme demandé {} i/s : {expected} images attendues, {delivered} rendues par ScreenCaptureKit (complètes + inchangées) ; images décodées remplacées avant l'interface {}",
            r.args.fps,
            l(&c.mailbox_overwritten)
        );
        println!(
            "tranches : I {}, P {}, B {}, autres {} ; DTS ≠ PTS : {} ; débit {:.0} kbit/s",
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            l(&c.dts_differs),
            l(&c.bytes) as f64 * 8.0 / elapsed.max(1e-9) / 1000.0
        );
        println!(
            "encodeur matériel {} (exigé à la création) ; décodeur matériel {} ; sessions de décodage {dec_sessions}",
            enc_hw.map_or("propriété non lisible".into(), |b| b.to_string()),
            dec_hw.map_or("non mesuré".into(), |b| b.to_string())
        );
        println!(
            "délai capture → render : {} ; sous 150 ms : {under_150}/{}",
            display.text(),
            display.count
        );
        println!(
            "délai arrivée dans le rappel → render : {}",
            pipeline.text()
        );
        println!(
            "processeur du processus : {} % d'un cœur",
            text_opt(cpu_pct, "")
        );
        println!("services du système : {helper_text}");
        println!(
            "total processus + services lisibles : {} % d'un cœur ({})",
            text_opt(total_cpu, ""),
            if r.args.sender_only {
                "partageur seul : capture, encodage, capture du son comptée sans analyse"
            } else {
                "le processus compte aussi l'affichage GPUI, les tonalités et l'analyse du son"
            }
        );
        if r.args.no_audio {
            println!("son : non capturé (--no-audio)");
        } else {
            println!(
                "son : {} tampons ({} au format inattendu), {n_sec} s analysées, niveau médian {rms_median:.1} dBFS, secondes avec du son (> −60 dBFS) {with_sound}",
                l(&c.audio_buffers),
                l(&c.audio_bad_format)
            );
            println!(
                "  tonalité de ce processus (1234 Hz, doit être absente) : présente {self_present}/{n_sec} s (contraste max {max_self_contrast:.1} dB)"
            );
            println!(
                "  tonalité d'afplay (777 Hz ; écran : présente attendue, fenêtre : absente attendue) : présente {other_present}/{n_sec} s"
            );
            println!(
                "  tonalité de ce processus jouée : {tone_frames} trames ; exclusion du processus {} ; fréquence observée du son capturé {audio_rate:.0} Hz (48000 attendus)",
                if r.args.no_exclude {
                    "DÉSACTIVÉE (contrôle positif)"
                } else {
                    "active"
                }
            );
            println!("  verdict son : {verdict}");
        }

        let json = format!(
            concat!(
                "{{\"test\":\"capture\",\"machine\":{},\"measured\":true,\"source\":{},\"source_kind\":\"{}\",",
                "\"end\":{},\"width\":{},\"height\":{},\"fps_target\":{},\"duration_s\":{:.1},",
                "\"captured\":{},\"idle\":{},\"other_status\":{},\"no_image\":{},\"encoded\":{},",
                "\"encoder_dropped\":{},\"encode_errors\":{},\"decoded\":{},\"decode_failed\":{},",
                "\"decode_submit_errors\":{},\"displayed\":{},\"replaced_before_render\":{},",
                "\"fps_captured\":{:.2},\"fps_displayed\":{:.2},",
                "\"slices\":{{\"i\":{},\"p\":{},\"b\":{},\"other\":{}}},\"dts_differs\":{},",
                "\"encoder_hw\":{},\"decoder_hw\":{},",
                "\"capture_to_render\":{},\"under_150ms\":{},\"arrival_to_render\":{},",
                "\"cpu_pct_one_core\":{},\"helpers_cpu_pct\":{},\"helpers_total_pct\":{},",
                "\"audio\":{},\"audio_seconds\":{},\"audio_rms_median_db\":{},\"audio_seconds_with_sound\":{},",
                "\"self_tone_present_s\":{},\"self_tone_max_contrast_db\":{},\"other_tone_present_s\":{},",
                "\"expected\":{},\"delivered\":{},\"mailbox_overwritten\":{},\"total_cpu_pct\":{},",
                "\"audio_rate_hz\":{:.0},\"self_tone_frames_played\":{},\"exclude_self\":{},\"audio_verdict\":{},",
                "\"sender_only\":{},\"interval_fps\":{:.3},\"format_mismatch\":{},\"first_mismatch\":{}}}"
            ),
            json_str(&machine),
            json_str(&r.source_text),
            r.source_kind,
            json_str(reason),
            r.args.width,
            r.args.height,
            r.args.fps,
            elapsed,
            captured,
            l(&c.idle),
            l(&c.other_status),
            l(&c.no_image),
            encoded,
            l(&c.encoder_dropped),
            l(&c.encode_errors),
            decoded,
            l(&c.decode_failed),
            l(&c.decode_submit_errors),
            displayed,
            l(&c.replaced_before_render),
            fps_captured,
            fps_displayed,
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            l(&c.dts_differs),
            enc_hw.map_or("null".into(), |b| b.to_string()),
            dec_hw.map_or("null".into(), |b| b.to_string()),
            display.json(),
            under_150,
            pipeline.json(),
            json_opt(cpu_pct),
            helper_json,
            json_opt(helper_total),
            !r.args.no_audio,
            n_sec,
            json_opt(Some(rms_median)),
            with_sound,
            self_present,
            json_opt(Some(max_self_contrast)),
            other_present,
            expected,
            delivered,
            l(&c.mailbox_overwritten),
            json_opt(total_cpu),
            audio_rate,
            tone_frames,
            !r.args.no_exclude,
            json_str(&verdict),
            r.args.sender_only,
            interval_fps,
            l(&c.format_mismatch),
            mismatch.as_deref().map_or("null".into(), json_str),
        );
        measure::emit_json("T20", &json, r.args.out.as_deref());
    }
}
