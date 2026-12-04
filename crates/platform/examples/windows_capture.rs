//! Prototype T21 (jetable, branche `proto/v1.2`) : partage d'écran Windows
//! en boucle locale, son compris.
//!
//! Chaîne : écran ou fenêtre choisi dans une liste construite à la main
//! (`--list`, puis `--monitor N`, `--window-title <texte>`, `--window-pid
//! <pid>` ou `--window N`) → Windows.Graphics.Capture
//! (BGRA, curseur visible) → processeur vidéo du GPU (BGRA → NV12, 1080p,
//! proportions gardées) → encodeur Media Foundation H.264 sans images B
//! (matériel d'abord, logiciel sinon) → octets Annex B → décodeur H.264 de
//! Microsoft → NV12 → BGRA → `RenderImage` dans GPUI (comme T18 Windows).
//!
//! `--sender-only` : capture → conversion → encodage, octets jetés, sans
//! décodage ni affichage ni tonalités (le son reste capturé et analysé) :
//! c'est le coût du partageur, celui du critère « moins de 10 % ».
//!
//! Son, mesuré plutôt qu'écouté : l'exemple joue lui-même 1234 Hz (la
//! « voix de Disvoice », jamais capturée) et lance un processus témoin
//! (`windows_capture.exe tone`, hors de son arbre de processus) qui joue
//! 777 Hz. Bouclage WASAPI par processus (build 20348, Windows 11) :
//! - écran : tout sauf ce processus → 777 Hz présente, 1234 Hz absente ;
//! - fenêtre : le processus de la fenêtre seul → 777 et 1234 Hz absentes,
//!   niveau non nul si l'application joue du son ;
//! - `--no-exclude` : toute la sortie → 777 et 1234 Hz présentes (contrôle
//!   positif du détecteur).
//!
//! ```text
//! windows_capture.exe --list
//! windows_capture.exe --monitor 1 --duration 300 --out t21.jsonl
//! ```

#[cfg(windows)]
#[path = "windows_shared/audio.rs"]
mod audio;
#[cfg(windows)]
#[path = "windows_shared/d3d.rs"]
mod d3d;
#[cfg(windows)]
#[path = "windows_shared/h264.rs"]
mod h264;
#[cfg(windows)]
#[path = "windows_shared/measure.rs"]
mod measure;
#[cfg(windows)]
#[path = "windows_shared/mf.rs"]
mod mf;
#[cfg(windows)]
#[path = "windows_shared/mf_decoder.rs"]
mod mf_decoder;
#[cfg(windows)]
#[path = "windows_shared/sources.rs"]
mod sources;
#[cfg(windows)]
#[path = "windows_shared/wgc.rs"]
mod wgc;

#[cfg(not(windows))]
fn main() {
    eprintln!("windows_capture : prototype Windows seulement.");
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use clap::{Parser, Subcommand, ValueEnum};
    use gpui::{
        App, AppContext as _, Application, AsyncApp, Bounds, Context, Entity, FocusHandle,
        InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render,
        RenderImage, Styled as _, StyledImage as _, Timer, Window, WindowBounds, WindowOptions,
        div, img, px, rgb, size,
    };
    use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;

    use crate::audio::{self, Analyzer, AudioCounters, Loopback};
    use crate::d3d::{Converter, Gpu, Nv12Staging, nv12_to_bgra};
    use crate::h264::SliceCounts;
    use crate::measure::{
        self, ComGuard, SendCom, Stats, host_ns, json_bool, json_opt, json_str, text_opt,
    };
    use crate::mf::{
        EncodedFrame, EncoderChoice, EncoderConfig, EncoderEvent, EncoderHandle, EncoderInfo,
        EncoderStats, FrameData, InputFrame, MfGuard, Profile,
    };
    use crate::mf_decoder::{DecodedFrame, Decoder, DecoderSummary};
    use crate::sources;
    use crate::wgc::{self, Arrived, Capture, Target};

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum Witness {
        /// Lancé par l'exemple, hors de son arbre de processus (WMI).
        Auto,
        /// Lancé à la main dans une autre console (`windows_capture.exe tone`).
        Manual,
        /// Pas de témoin.
        None,
    }

    /// Prototype T21 : partage d'écran Windows en boucle locale.
    #[derive(Parser, Debug, Clone)]
    #[command(args_conflicts_with_subcommands = true)]
    struct Args {
        #[command(subcommand)]
        command: Option<Command>,
        /// Liste les écrans et les fenêtres partageables, puis quitte.
        #[arg(long)]
        list: bool,
        /// Écran à partager (numéro de `--list`).
        #[arg(long, conflicts_with_all = ["window", "window_title", "window_pid"])]
        monitor: Option<usize>,
        /// Fenêtre à partager (numéro de `--list`, qui peut changer d'un
        /// lancement à l'autre : préférer `--window-title` ou `--window-pid`).
        #[arg(long, conflicts_with_all = ["window_title", "window_pid"])]
        window: Option<usize>,
        /// Fenêtre à partager : sous-chaîne de son titre (sans tenir compte
        /// de la casse) ; doit désigner une seule fenêtre de `--list`.
        #[arg(long)]
        window_title: Option<String>,
        /// Fenêtre à partager : processus propriétaire (pid de `--list`) ;
        /// combinable avec `--window-title` si le processus a plusieurs
        /// fenêtres.
        #[arg(long)]
        window_pid: Option<u32>,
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
        #[arg(long, value_enum, default_value_t = EncoderChoice::Auto)]
        encoder: EncoderChoice,
        #[arg(long, value_enum, default_value_t = Profile::High)]
        profile: Profile,
        /// Partageur seul : ni décodage, ni affichage, ni tonalités.
        #[arg(long)]
        sender_only: bool,
        /// Ni capture du son, ni tonalités.
        #[arg(long)]
        no_audio: bool,
        /// Contrôle positif : toute la sortie, sans exclusion.
        #[arg(long)]
        no_exclude: bool,
        /// Niveau de la tonalité de ce processus (1234 Hz), en dBFS.
        #[arg(long, default_value_t = -24.0, allow_hyphen_values = true)]
        self_tone_db: f64,
        /// Niveau de la tonalité du témoin (777 Hz), en dBFS.
        #[arg(long, default_value_t = -24.0, allow_hyphen_values = true)]
        other_tone_db: f64,
        #[arg(long, value_enum, default_value_t = Witness::Auto)]
        witness: Witness,
        /// Décodeur sans le GPU.
        #[arg(long)]
        sw_decoder: bool,
        /// Encodeur sans le périphérique D3D11 : images NV12 relues en
        /// mémoire (repli si l'entrée en textures échoue).
        #[arg(long)]
        cpu_input: bool,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    #[derive(Subcommand, Debug, Clone)]
    enum Command {
        /// Processus témoin : joue une tonalité (lancé par l'exemple ou à la main).
        Tone {
            #[arg(long, default_value_t = audio::OTHER_HZ)]
            hz: f64,
            #[arg(long, default_value_t = -24.0, allow_hyphen_values = true)]
            db: f64,
            #[arg(long, default_value_t = 900)]
            seconds: u64,
            /// S'arrête avec ce processus.
            #[arg(long)]
            parent_pid: Option<u32>,
        },
    }

    // -----------------------------------------------------------------------
    // État partagé
    // -----------------------------------------------------------------------

    #[derive(Default)]
    struct Counters {
        arrived: AtomicU64,
        skipped_pacing: AtomicU64,
        accepted: AtomicU64,
        ring_full: AtomicU64,
        convert_errors: AtomicU64,
        readback_errors: AtomicU64,
        submitted: AtomicU64,
        capture_errors: AtomicU64,
        pool_recreated: AtomicU64,
        encoded: AtomicU64,
        dropped_queue: AtomicU64,
        dropped_by_mft: AtomicU64,
        encoder_errors: AtomicU64,
        keyframes: AtomicU64,
        bytes: AtomicU64,
        decoded: AtomicU64,
        decode_errors: AtomicU64,
        mailbox_overwritten: AtomicU64,
        displayed: AtomicU64,
        convert_cpu_us: AtomicU64,
        thread_cpu_failed: AtomicBool,
        slices: Mutex<SliceCounts>,
        first_error: Mutex<Option<String>>,
        last_size: Mutex<(u32, u32)>,
    }

    struct Shared {
        counters: Counters,
        /// Horodatage de capture du système (ns), par image acceptée.
        capture_ns: Vec<AtomicU64>,
        /// Arrivée dans notre rappel, par image.
        arrival_ns: Vec<AtomicU64>,
        encoded_ns: Vec<AtomicU64>,
        decoded_ns: Vec<AtomicU64>,
        display_latency: Mutex<Vec<f64>>,
        pipeline_latency: Mutex<Vec<f64>>,
        mailbox: Mutex<Option<(u64, Arc<RenderImage>)>>,
        analyzer: Arc<Mutex<Analyzer>>,
        audio: Arc<AudioCounters>,
        self_tone_frames: Arc<AtomicU64>,
        stop: AtomicBool,
        /// Le relevé de départ est pris : les images comptent.
        measuring: AtomicBool,
    }

    impl Shared {
        fn set(v: &[AtomicU64], id: u64, ns: u64) {
            if let Some(slot) = v.get(id as usize) {
                slot.store(ns, Ordering::Relaxed);
            }
        }

        fn get(v: &[AtomicU64], id: u64) -> u64 {
            v.get(id as usize).map_or(0, |s| s.load(Ordering::Relaxed))
        }

        fn note_error(&self, text: String) {
            if let Ok(mut first) = self.counters.first_error.lock()
                && first.is_none()
            {
                eprintln!("{text}");
                *first = Some(text);
            }
        }
    }

    /// Ce que le rappel de capture possède : conversion, anneau de textures
    /// NV12, encodeur.
    struct CaptureCtx {
        converter: Converter,
        ring: Vec<(ID3D11Texture2D, Arc<()>)>,
        /// Relecture en mémoire si l'encodeur n'accepte pas les textures.
        staging: Option<Nv12Staging>,
        encoder: Option<EncoderHandle>,
        gpu_input: bool,
        period_ns: u64,
        next_due_ns: u64,
        next_id: u64,
    }

    /// Une image capturée : rythme, conversion, envoi à l'encodeur.
    fn on_frame(shared: &Shared, ctx: &Mutex<CaptureCtx>, frame: Arrived) {
        let arrival = host_ns();
        let c = &shared.counters;
        if !shared.measuring.load(Ordering::Acquire) || shared.stop.load(Ordering::Relaxed) {
            return;
        }
        c.arrived.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut s) = c.last_size.lock() {
            *s = (frame.width, frame.height);
        }
        let Ok(mut ctx) = ctx.lock() else { return };
        // Rythme : le système rend jusqu'à la fréquence de l'écran ; on
        // garde une image par période (tolérance de 4 ms).
        let t = frame.captured_ns;
        if ctx.next_due_ns != 0 && t + 4_000_000 < ctx.next_due_ns {
            c.skipped_pacing.fetch_add(1, Ordering::Relaxed);
            return;
        }
        ctx.next_due_ns = if ctx.next_due_ns == 0 || t > ctx.next_due_ns + ctx.period_ns {
            t + ctx.period_ns
        } else {
            ctx.next_due_ns + ctx.period_ns
        };
        c.accepted.fetch_add(1, Ordering::Relaxed);
        let before = measure::thread_cpu_time();
        let Some(slot) = ctx
            .ring
            .iter()
            .position(|(_, hold)| Arc::strong_count(hold) == 1)
        else {
            c.ring_full.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let (texture, hold) = ctx.ring[slot].clone();
        let ctx = &mut *ctx;
        if let Err(e) = ctx
            .converter
            .convert(&frame.texture, frame.width, frame.height, &texture)
        {
            c.convert_errors.fetch_add(1, Ordering::Relaxed);
            shared.note_error(format!("conversion NV12 : {e:#}"));
            return;
        }
        let data = if ctx.gpu_input {
            // SAFETY: texture du périphérique partagé, libre de fil.
            FrameData::Gpu(unsafe { SendCom::new(texture) })
        } else {
            let mut bytes = Vec::new();
            match ctx
                .staging
                .as_ref()
                .map(|s| s.download(&texture, &mut bytes))
            {
                Some(Ok(())) => FrameData::Cpu(bytes),
                Some(Err(e)) => {
                    c.readback_errors.fetch_add(1, Ordering::Relaxed);
                    shared.note_error(format!("relecture NV12 : {e:#}"));
                    return;
                }
                None => return,
            }
        };
        match before.zip(measure::thread_cpu_time()) {
            Some((a, b)) => {
                c.convert_cpu_us
                    .fetch_add(b.saturating_sub(a).as_micros() as u64, Ordering::Relaxed);
            }
            None => c.thread_cpu_failed.store(true, Ordering::Relaxed),
        }
        let id = ctx.next_id;
        ctx.next_id += 1;
        Shared::set(&shared.capture_ns, id, t);
        Shared::set(&shared.arrival_ns, id, arrival);
        let hold = if ctx.gpu_input { Some(hold) } else { None };
        if let Some(encoder) = &ctx.encoder
            && encoder.submit(InputFrame { id, data, hold })
        {
            c.submitted.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn on_encoded(
        shared: &Shared,
        tx: &Mutex<Option<mpsc::Sender<EncodedFrame>>>,
        event: EncoderEvent,
    ) {
        let c = &shared.counters;
        match event {
            EncoderEvent::Dropped { by_mft, .. } => {
                if by_mft {
                    c.dropped_by_mft.fetch_add(1, Ordering::Relaxed);
                } else {
                    c.dropped_queue.fetch_add(1, Ordering::Relaxed);
                }
            }
            EncoderEvent::Error(text) => {
                c.encoder_errors.fetch_add(1, Ordering::Relaxed);
                shared.note_error(text);
            }
            EncoderEvent::Frame(frame) => {
                c.encoded.fetch_add(1, Ordering::Relaxed);
                c.bytes
                    .fetch_add(frame.data.len() as u64, Ordering::Relaxed);
                if frame.keyframe {
                    c.keyframes.fetch_add(1, Ordering::Relaxed);
                }
                if let Ok(mut s) = c.slices.lock() {
                    s.add(&frame.slices);
                }
                Shared::set(&shared.encoded_ns, frame.id, frame.encoded_ns);
                if let Ok(guard) = tx.lock()
                    && let Some(tx) = guard.as_ref()
                {
                    let _ = tx.send(frame);
                }
            }
        }
    }

    /// Image décodée → BGRA → `RenderImage` dans la boîte aux lettres.
    fn on_decoded(
        shared: &Shared,
        frame: DecodedFrame,
        width: usize,
        height: usize,
        wake: &async_channel::Sender<()>,
    ) {
        let c = &shared.counters;
        c.decoded.fetch_add(1, Ordering::Relaxed);
        Shared::set(&shared.decoded_ns, frame.id, frame.decoded_ns);
        let mut bgra = vec![0u8; width * height * 4];
        nv12_to_bgra(&frame.y, &frame.uv, width, height, &mut bgra);
        let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, bgra) else {
            return;
        };
        let picture = Arc::new(RenderImage::new([image::Frame::new(buffer)]));
        let previous = shared
            .mailbox
            .lock()
            .map(|mut slot| slot.replace((frame.id, picture)))
            .unwrap_or(None);
        if previous.is_some() {
            c.mailbox_overwritten.fetch_add(1, Ordering::Relaxed);
        }
        let _ = wake.try_send(());
    }

    // -----------------------------------------------------------------------
    // Vue vidéo (comme T18 sous Windows)
    // -----------------------------------------------------------------------

    struct VideoView {
        shared: Arc<Shared>,
        current: Option<(u64, Arc<RenderImage>)>,
        last_rendered: Option<u64>,
        rendered_image: Option<Arc<RenderImage>>,
        replaced_unrendered: u64,
        focus: FocusHandle,
        on_quit: Arc<dyn Fn(&mut App)>,
    }

    impl VideoView {
        fn push(&mut self, frame: (u64, Arc<RenderImage>), cx: &mut Context<Self>) {
            if let Some(old) = self.current.replace(frame)
                && self.last_rendered != Some(old.0)
            {
                self.replaced_unrendered += 1;
            }
            cx.notify();
        }
    }

    impl Render for VideoView {
        fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let now = host_ns();
            let on_quit = self.on_quit.clone();
            let root = div()
                .size_full()
                .bg(rgb(0x000000))
                .track_focus(&self.focus)
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "escape" | "q") {
                        on_quit(cx);
                    }
                });
            let Some((id, image)) = &self.current else {
                return root;
            };
            if self.last_rendered != Some(*id) {
                self.last_rendered = Some(*id);
                let s = &self.shared;
                s.counters.displayed.fetch_add(1, Ordering::Relaxed);
                let captured = Shared::get(&s.capture_ns, *id);
                let arrived = Shared::get(&s.arrival_ns, *id);
                if captured > 0
                    && let Ok(mut v) = s.display_latency.lock()
                {
                    v.push(now.saturating_sub(captured) as f64 / 1e6);
                }
                if arrived > 0
                    && let Ok(mut v) = s.pipeline_latency.lock()
                {
                    v.push(now.saturating_sub(arrived) as f64 / 1e6);
                }
                if let Some(old) = self.rendered_image.replace(image.clone()) {
                    // Retire l'image précédente de l'atlas de la fenêtre.
                    let _ = window.drop_image(old);
                }
            }
            root.child(
                img(image.clone())
                    .object_fit(ObjectFit::Contain)
                    .size_full(),
            )
        }
    }

    // -----------------------------------------------------------------------
    // Démarrage
    // -----------------------------------------------------------------------

    /// Source choisie : description, cible et processus (fenêtre).
    struct Chosen {
        label: String,
        target: Target,
        window_pid: Option<u32>,
    }

    fn print_list(monitors: &[sources::Monitor], windows: &[sources::Window]) {
        println!("Écrans (--monitor N) :");
        for (i, m) in monitors.iter().enumerate() {
            println!(
                "  {:>2}. {} {}x{} à ({}, {}){}",
                i + 1,
                m.device,
                m.rect.right - m.rect.left,
                m.rect.bottom - m.rect.top,
                m.rect.left,
                m.rect.top,
                if m.primary { " — principal" } else { "" }
            );
        }
        println!("Fenêtres (--window N) :");
        for (i, w) in windows.iter().enumerate() {
            println!(
                "  {:>2}. « {} » — {} (pid {}) {}x{}{}",
                i + 1,
                w.title,
                w.exe,
                w.pid,
                w.rect.right - w.rect.left,
                w.rect.bottom - w.rect.top,
                if w.minimized { " — réduite" } else { "" }
            );
        }
    }

    /// Fenêtre désignée par une sous-chaîne du titre et/ou un pid : une
    /// seule doit correspondre.
    fn find_window<'a>(
        windows: &'a [sources::Window],
        title: Option<&str>,
        pid: Option<u32>,
    ) -> anyhow::Result<&'a sources::Window> {
        let needle = title.map(str::to_lowercase);
        let matches: Vec<&sources::Window> = windows
            .iter()
            .filter(|w| pid.is_none_or(|p| w.pid == p))
            .filter(|w| {
                needle
                    .as_deref()
                    .is_none_or(|n| w.title.to_lowercase().contains(n))
            })
            .collect();
        match matches.as_slice() {
            [one] => Ok(one),
            [] => anyhow::bail!(
                "aucune fenêtre ne correspond (titre {title:?}, pid {pid:?}) : voir --list"
            ),
            many => anyhow::bail!(
                "{} fenêtres correspondent (titre {title:?}, pid {pid:?}), préciser : {}",
                many.len(),
                many.iter()
                    .map(|w| format!("« {} » (pid {})", w.title, w.pid))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    fn choose(args: &Args) -> anyhow::Result<Option<Chosen>> {
        let monitors = sources::monitors();
        let windows = sources::windows();
        let by_window =
            args.window.is_some() || args.window_title.is_some() || args.window_pid.is_some();
        if args.list || (args.monitor.is_none() && !by_window) {
            print_list(&monitors, &windows);
            if !args.list {
                println!(
                    "\nChoisir avec --monitor N, --window-title <texte>, --window-pid <pid> ou --window N."
                );
            }
            return Ok(None);
        }
        if let Some(n) = args.monitor {
            let m = n
                .checked_sub(1)
                .and_then(|i| monitors.get(i))
                .ok_or_else(|| anyhow::anyhow!("écran {n} absent de la liste (--list)"))?;
            return Ok(Some(Chosen {
                label: format!(
                    "écran {} {}x{}{}",
                    m.device,
                    m.rect.right - m.rect.left,
                    m.rect.bottom - m.rect.top,
                    if m.primary { " (principal)" } else { "" }
                ),
                target: Target::Monitor(m.handle),
                window_pid: None,
            }));
        }
        let w = match args.window {
            Some(n) => n
                .checked_sub(1)
                .and_then(|i| windows.get(i))
                .ok_or_else(|| anyhow::anyhow!("fenêtre {n} absente de la liste (--list)"))?,
            None => find_window(&windows, args.window_title.as_deref(), args.window_pid)?,
        };
        Ok(Some(Chosen {
            label: format!("fenêtre « {} » — {} (pid {})", w.title, w.exe, w.pid),
            target: Target::Window(w.hwnd),
            window_pid: Some(w.pid),
        }))
    }

    /// Ce que l'arrêt doit relâcher et ce que le récapitulatif lit.
    struct Run {
        args: Args,
        shared: Arc<Shared>,
        source: String,
        /// Processus de la fenêtre partagée (`None` pour un écran).
        source_pid: Option<u32>,
        adapter: String,
        info: EncoderInfo,
        gpu_input: bool,
        applied: Vec<String>,
        audio_target: Option<Loopback>,
        audio_status: String,
        witness: String,
        started: Instant,
        cpu_start: measure::CpuSample,
        memory_start: Option<(u64, u64)>,
        capture_stop: Option<mpsc::Sender<()>>,
        capture_done: Option<mpsc::Receiver<()>>,
        ctx: Arc<SendCom<Mutex<CaptureCtx>>>,
        decoder_tx: Arc<Mutex<Option<mpsc::Sender<EncodedFrame>>>>,
        decoder_done: Option<mpsc::Receiver<anyhow::Result<DecoderSummary>>>,
        tone: Option<SendCom<cpal::Stream>>,
        audio_thread: Option<std::thread::JoinHandle<()>>,
        audio_stop: Arc<AtomicBool>,
        video: Option<Entity<VideoView>>,
        finished: bool,
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        if let Some(Command::Tone {
            hz,
            db,
            seconds,
            parent_pid,
        }) = args.command
        {
            let _com = ComGuard::mta();
            return audio::run_witness(hz, db, seconds, parent_pid);
        }
        anyhow::ensure!(args.fps == 30 || args.fps == 60, "--fps : 30 ou 60");
        anyhow::ensure!(
            args.width >= 640 && args.height >= 360 && args.width % 2 == 0 && args.height % 2 == 0,
            "--width et --height pairs, au moins 640 × 360"
        );
        let Some(chosen) = choose(&args)? else {
            return Ok(());
        };
        if !wgc::supported() {
            println!(
                "non mesuré : Windows.Graphics.Capture n'est pas pris en charge sur ce système."
            );
            let json = format!(
                "{{\"test\":\"capture\",\"machine\":{},\"measured\":false,\"reason\":\"GraphicsCaptureSession::IsSupported = false\"}}",
                json_str(&measure::machine())
            );
            measure::emit_json(&json, args.out.as_deref());
            return Ok(());
        }
        let run = setup(args, chosen)?;
        let sender_only = run.lock().map(|r| r.args.sender_only).unwrap_or(true);
        if sender_only {
            run_console(&run);
            Ok(())
        } else {
            run_gpui(run);
            Ok(())
        }
    }

    fn setup(args: Args, chosen: Chosen) -> anyhow::Result<Arc<Mutex<Run>>> {
        let _com = ComGuard::mta();
        let _mf = MfGuard::start()?;
        let capacity = (args.duration as usize + 30) * 240;
        let make = || (0..capacity).map(|_| AtomicU64::new(0)).collect::<Vec<_>>();
        let shared = Arc::new(Shared {
            counters: Counters::default(),
            capture_ns: make(),
            arrival_ns: make(),
            encoded_ns: make(),
            decoded_ns: make(),
            display_latency: Mutex::new(Vec::new()),
            pipeline_latency: Mutex::new(Vec::new()),
            mailbox: Mutex::new(None),
            analyzer: Arc::new(Mutex::new(Analyzer::new(f64::from(audio::CAPTURE_RATE)))),
            audio: Arc::new(AudioCounters::default()),
            self_tone_frames: Arc::new(AtomicU64::new(0)),
            stop: AtomicBool::new(false),
            measuring: AtomicBool::new(false),
        });
        let gpu = Gpu::new()?;
        let adapter = gpu.adapter.clone();
        let bitrate_bps = args
            .bitrate_kbps
            .unwrap_or(if args.fps == 60 { 6000 } else { 4000 })
            * 1000;
        let config = EncoderConfig {
            width: args.width,
            height: args.height,
            fps: args.fps,
            bitrate_bps,
            profile: args.profile,
            gop: args.fps * 10,
        };

        // Décodeur (boucle locale seulement).
        let decoder_tx: Arc<Mutex<Option<mpsc::Sender<EncodedFrame>>>> = Arc::new(Mutex::new(None));
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let mut decoder_done = None;
        if !args.sender_only {
            let (tx, rx) = mpsc::channel::<EncodedFrame>();
            if let Ok(mut slot) = decoder_tx.lock() {
                *slot = Some(tx);
            }
            let (done_tx, done_rx) = mpsc::sync_channel(1);
            decoder_done = Some(done_rx);
            let shared = shared.clone();
            // SAFETY: périphérique D3D11 libre de fil.
            let dec_gpu = unsafe {
                SendCom::new(if args.sw_decoder {
                    None
                } else {
                    Some(gpu.clone())
                })
            };
            let (w, h, fps) = (args.width, args.height, args.fps);
            let wake = wake_tx.clone();
            std::thread::Builder::new()
                .name("décodeur".into())
                .spawn(move || {
                    let dec_gpu = dec_gpu;
                    let _com = ComGuard::mta();
                    let result = (|| {
                        let _mf = MfGuard::start()?;
                        let mut decoder = Decoder::new(dec_gpu.get().as_ref(), w, h, fps)?;
                        let mut out = Vec::new();
                        while let Ok(frame) = rx.recv() {
                            if let Err(e) = decoder.decode(&frame, &mut out) {
                                shared
                                    .counters
                                    .decode_errors
                                    .fetch_add(1, Ordering::Relaxed);
                                shared.note_error(format!(
                                    "décodage de l'image {} : {e:#}",
                                    frame.id
                                ));
                            }
                            for d in out.drain(..) {
                                on_decoded(&shared, d, w as usize, h as usize, &wake);
                            }
                        }
                        Ok(decoder.summary())
                    })();
                    let _ = done_tx.send(result);
                })?;
        }

        let sink_shared = shared.clone();
        let sink_tx = decoder_tx.clone();
        let encoder = EncoderHandle::spawn(
            (!args.cpu_input).then(|| gpu.clone()),
            config,
            args.encoder,
            Box::new(move |event| on_encoded(&sink_shared, &sink_tx, event)),
        )?;
        let info = encoder.info.clone();
        let gpu_input = info.d3d;
        println!(
            "encodeur : {} ({}, entrée {})",
            info.name,
            if info.hardware {
                "matériel"
            } else {
                "logiciel"
            },
            if gpu_input {
                "textures GPU"
            } else {
                "mémoire"
            }
        );
        let mut ring = Vec::new();
        for _ in 0..6 {
            ring.push((
                gpu.texture(args.width, args.height, DXGI_FORMAT_NV12, false)?,
                Arc::new(()),
            ));
        }
        // SAFETY: le contexte (conversion D3D11, textures, encodeur) n'est
        // touché que sous son mutex ; les objets D3D11 sont libres de fil et
        // le contexte immédiat est protégé (`SetMultithreadProtected`).
        let ctx = Arc::new(unsafe {
            SendCom::new(Mutex::new(CaptureCtx {
                converter: Converter::new(&gpu, args.width, args.height)?,
                ring,
                staging: if gpu_input {
                    None
                } else {
                    Some(Nv12Staging::new(&gpu, args.width, args.height)?)
                },
                encoder: Some(encoder),
                gpu_input,
                period_ns: 1_000_000_000 / u64::from(args.fps),
                next_due_ns: 0,
                next_id: 0,
            }))
        });

        // Son : bouclage selon la source, tonalités en boucle locale.
        let mut audio_target = None;
        let mut audio_status = "désactivé (--no-audio)".to_string();
        let mut witness = "aucun".to_string();
        let mut tone = None;
        let mut audio_thread = None;
        let audio_stop = Arc::new(AtomicBool::new(false));
        if !args.no_audio {
            let target = if args.no_exclude {
                Loopback::Endpoint
            } else {
                match chosen.window_pid {
                    Some(pid) => Loopback::IncludeTree(pid),
                    None => Loopback::ExcludeTree(std::process::id()),
                }
            };
            audio_target = Some(target);
            let build = measure::windows_build();
            let process_loopback = target != Loopback::Endpoint;
            if process_loopback && build.is_none_or(|b| b < measure::PROCESS_LOOPBACK_BUILD) {
                audio_status = format!(
                    "non mesuré : build {} < {} (Windows 10) ; bouclage par processus indisponible, partage sans son",
                    build.map_or("?".into(), |b| b.to_string()),
                    measure::PROCESS_LOOPBACK_BUILD
                );
                println!("{audio_status}");
            } else {
                if !args.sender_only {
                    match audio::play_tone(
                        audio::SELF_HZ,
                        args.self_tone_db,
                        shared.self_tone_frames.clone(),
                    ) {
                        // SAFETY: le flux cpal n'est que gardé
                        // vivant puis libéré, jamais utilisé d'un autre fil.
                        Ok(stream) => tone = Some(unsafe { SendCom::new(stream) }),
                        Err(e) => eprintln!("tonalité de ce processus : {e:#}"),
                    }
                    witness = match args.witness {
                        Witness::None => "aucun (--witness none)".into(),
                        Witness::Manual => format!(
                            "à la main : lancer dans une autre console « windows_capture.exe tone --parent-pid {} »",
                            std::process::id()
                        ),
                        Witness::Auto => {
                            match audio::spawn_witness_outside_tree(
                                audio::OTHER_HZ,
                                args.other_tone_db,
                                args.duration + 120,
                            ) {
                                Ok(pid) => format!("lancé hors de l'arbre (WMI), pid {pid}"),
                                Err(e) => format!(
                                    "échec du lancement ({e:#}) : relancer avec --witness manual"
                                ),
                            }
                        }
                    };
                    println!("témoin 777 Hz : {witness}");
                }
                match audio::spawn_loopback(
                    target,
                    shared.analyzer.clone(),
                    shared.audio.clone(),
                    audio_stop.clone(),
                ) {
                    Ok(handle) => {
                        audio_status = format!("capturé : {}", target.label());
                        audio_thread = Some(handle);
                    }
                    Err(e) => {
                        audio_status = format!("non mesuré : bouclage impossible ({e:#})");
                        println!("{audio_status}");
                    }
                }
            }
        }

        // Capture : son propre fil MTA, qui garde la session vivante.
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<anyhow::Result<Vec<String>>>(1);
        {
            let shared = shared.clone();
            let ctx = ctx.clone();
            // SAFETY: périphérique D3D11 libre de fil ; la cible est un
            // simple handle de fenêtre ou d'écran, valable dans tout le
            // processus.
            let (cap_gpu, target) =
                unsafe { (SendCom::new(gpu.clone()), SendCom::new(chosen.target)) };
            // Demi-période : le système ne livre une image que si l'écran a
            // changé, au plus une par intervalle ; à une période pleine, la
            // gigue fait sauter des images. Le rythme est tenu par `on_frame`.
            let interval = 10_000_000 / i64::from(args.fps) / 2;
            std::thread::Builder::new()
                .name("capture".into())
                .spawn(move || {
                    let (cap_gpu, target) = (cap_gpu, target);
                    let _com = ComGuard::mta();
                    let started = (|| {
                        let item = wgc::create_item(*target.get())?;
                        let (s1, s2, s3) = (shared.clone(), shared.clone(), shared.clone());
                        let frame_ctx = ctx.clone();
                        Capture::start(
                            cap_gpu.get(),
                            &item,
                            Some(interval),
                            move |frame| on_frame(&s1, frame_ctx.get(), frame),
                            move |text| {
                                s2.counters.capture_errors.fetch_add(1, Ordering::Relaxed);
                                s2.note_error(text);
                            },
                            move |_, _| {
                                s3.counters.pool_recreated.fetch_add(1, Ordering::Relaxed);
                            },
                        )
                    })();
                    match started {
                        Ok((capture, applied)) => {
                            let _ = ready_tx.send(Ok(applied.notes));
                            let _ = stop_rx.recv();
                            capture.stop();
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                        }
                    }
                    let _ = done_tx.send(());
                })?;
        }
        let applied = ready_rx
            .recv()
            .map_err(|_| anyhow::anyhow!("le fil de capture s'est arrêté au démarrage"))??;
        println!(
            "source : {} ; réglages : {}",
            chosen.label,
            applied.join(", ")
        );

        // Début de la mesure.
        let memory_start = measure::process_memory();
        let cpu_start = measure::CpuSample::now();
        let started = Instant::now();
        shared.measuring.store(true, Ordering::Release);
        let run = Arc::new(Mutex::new(Run {
            args,
            shared,
            source: chosen.label,
            source_pid: chosen.window_pid,
            adapter,
            info,
            gpu_input,
            applied,
            audio_target,
            audio_status,
            witness,
            started,
            cpu_start,
            memory_start,
            capture_stop: Some(stop_tx),
            capture_done: Some(done_rx),
            ctx,
            decoder_tx,
            decoder_done,
            tone,
            audio_thread,
            audio_stop,
            video: None,
            finished: false,
        }));
        WAKE.with_borrow_mut(|w| *w = Some(wake_rx));
        Ok(run)
    }

    thread_local! {
        /// Réveil de l'interface à chaque image décodée (fil principal).
        static WAKE: std::cell::RefCell<Option<async_channel::Receiver<()>>> =
            const { std::cell::RefCell::new(None) };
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
        let audio = shared
            .analyzer
            .lock()
            .ok()
            .and_then(|a| a.seconds.last().copied())
            .map_or("son : —".to_string(), |s| {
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
            "{elapsed}/{total} s — arrivées {} (rythme {}), envoyées {}, encodées {}, décodées {}, affichées {} — délai {last_latency:.0} ms — {audio}",
            l(&c.arrived),
            l(&c.skipped_pacing),
            l(&c.submitted),
            l(&c.encoded),
            l(&c.decoded),
            l(&c.displayed)
        )
    }

    fn run_console(run: &Arc<Mutex<Run>>) {
        let (shared, duration) = match run.lock() {
            Ok(r) => (r.shared.clone(), r.args.duration),
            Err(_) => return,
        };
        let started = Instant::now();
        let deadline = started + Duration::from_secs(duration);
        while Instant::now() < deadline {
            std::thread::sleep(
                Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now())),
            );
            let s = started.elapsed().as_secs();
            if s > 0 && s.is_multiple_of(10) {
                eprintln!("{}", status_line(&shared, s, duration));
            }
        }
        finish(run, "durée écoulée", None);
    }

    fn run_gpui(run: Arc<Mutex<Run>>) {
        let Some(wake_rx) = WAKE.with_borrow_mut(Option::take) else {
            return;
        };
        Application::new().run(move |cx: &mut App| {
            let on_quit: Arc<dyn Fn(&mut App)> = {
                let run = run.clone();
                Arc::new(move |cx: &mut App| finish(&run, "interrompue", Some(cx)))
            };
            let (shared, duration) = match run.lock() {
                Ok(r) => (r.shared.clone(), r.args.duration),
                Err(_) => return,
            };
            let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..WindowOptions::default()
                },
                {
                    let shared = shared.clone();
                    let on_quit = on_quit.clone();
                    move |window, cx| {
                        cx.new(|cx| {
                            let view = VideoView {
                                shared,
                                current: None,
                                last_rendered: None,
                                rendered_image: None,
                                replaced_unrendered: 0,
                                focus: cx.focus_handle(),
                                on_quit,
                            };
                            view.focus.focus(window);
                            view
                        })
                    }
                },
            );
            let video = match opened.and_then(|h| h.entity(cx)) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("fenêtre vidéo : {e}");
                    finish(&run, "fenêtre vidéo impossible", Some(cx));
                    return;
                }
            };
            if let Ok(mut r) = run.lock() {
                r.video = Some(video.clone());
            }
            {
                let on_quit = on_quit.clone();
                cx.on_window_closed(move |cx| on_quit(cx)).detach();
            }
            cx.activate(true);
            cx.spawn({
                let shared = shared.clone();
                async move |cx: &mut AsyncApp| {
                    while wake_rx.recv().await.is_ok() {
                        let frame = shared.mailbox.lock().ok().and_then(|mut slot| slot.take());
                        if let Some(frame) = frame
                            && video.update(cx, |view, cx| view.push(frame, cx)).is_err()
                        {
                            break;
                        }
                    }
                }
            })
            .detach();
            cx.spawn({
                let shared = shared.clone();
                async move |_cx: &mut AsyncApp| {
                    let mut s = 0u64;
                    loop {
                        Timer::after(Duration::from_secs(10)).await;
                        s += 10;
                        if shared.stop.load(Ordering::Relaxed) {
                            return;
                        }
                        eprintln!("{}", status_line(&shared, s, duration));
                    }
                }
            })
            .detach();
            let run = run.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                Timer::after(Duration::from_secs(duration)).await;
                let _ = cx.update(|cx| finish(&run, "durée écoulée", Some(cx)));
            })
            .detach();
        });
    }

    // -----------------------------------------------------------------------
    // Fin et récapitulatif
    // -----------------------------------------------------------------------

    fn finish(run: &Arc<Mutex<Run>>, reason: &str, cx: Option<&mut App>) {
        let Ok(mut r) = run.lock() else { return };
        if r.finished {
            return;
        }
        r.finished = true;
        // Relevés de fin avant tout arrêt.
        let elapsed = r.started.elapsed().as_secs_f64();
        let cpu_end = measure::CpuSample::now();
        let memory_end = measure::process_memory();
        r.shared.stop.store(true, Ordering::Relaxed);
        if let Some(stop) = r.capture_stop.take() {
            let _ = stop.send(());
        }
        if let Some(done) = r.capture_done.take() {
            let _ = done.recv_timeout(Duration::from_secs(3));
        }
        let encoder = r.ctx.get().lock().ok().and_then(|mut c| c.encoder.take());
        let enc_stats = encoder.and_then(|e| e.finish(Duration::from_secs(5)));
        if let Ok(mut tx) = r.decoder_tx.lock() {
            tx.take();
        }
        let decoder = r
            .decoder_done
            .take()
            .and_then(|rx| rx.recv_timeout(Duration::from_secs(5)).ok())
            .and_then(|res| match res {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("décodeur : {e:#}");
                    None
                }
            });
        r.tone.take();
        let replaced_unrendered = match (&r.video, cx.as_deref()) {
            (Some(video), Some(cx)) => Some(video.read(cx).replaced_unrendered),
            _ => None,
        };
        let cpu = cpu_end.since(&r.cpu_start);
        report(
            &r,
            reason,
            elapsed,
            cpu,
            memory_end,
            enc_stats,
            decoder,
            replaced_unrendered,
        );
        r.audio_stop.store(true, Ordering::Relaxed);
        if let Some(h) = r.audio_thread.take() {
            let _ = h.join();
        }
        drop(r);
        if let Some(cx) = cx {
            cx.quit();
        }
    }

    /// Verdict automatique du son selon la source (comme T20).
    fn audio_verdict(
        target: Option<Loopback>,
        tone_frames: u64,
        seconds: usize,
        self_present: usize,
        other_present: usize,
        with_sound: usize,
    ) -> String {
        let Some(target) = target else {
            return "non mesuré (son désactivé)".into();
        };
        if seconds == 0 {
            return "non mesuré (aucun son analysé)".into();
        }
        if tone_frames == 0 {
            return "non mesuré (la tonalité de ce processus n'a pas été jouée)".into();
        }
        let most = |n: usize| n * 10 >= seconds * 9;
        match target {
            Loopback::Endpoint if most(self_present) && most(other_present) => {
                "contrôle positif réussi : sans exclusion, voix (1234 Hz) et témoin (777 Hz) détectés".into()
            }
            Loopback::Endpoint => format!(
                "contrôle positif ÉCHOUÉ : voix présente {self_present} s, témoin présent {other_present} s sur {seconds} s"
            ),
            Loopback::ExcludeTree(_) if self_present == 0 && most(other_present) => {
                "réussi : son du système capturé (témoin présent), voix de ce processus absente".into()
            }
            Loopback::ExcludeTree(_) if self_present == 0 => {
                "non concluant : voix absente mais témoin absent aussi (témoin lancé ?)".into()
            }
            Loopback::IncludeTree(_) if self_present == 0 && other_present == 0 && most(with_sound) => {
                "réussi : son de l'application seule (témoin et voix absents, son présent)".into()
            }
            Loopback::IncludeTree(_) if self_present == 0 && other_present == 0 => {
                "non concluant : l'application choisie n'a pas joué de son pendant l'essai".into()
            }
            _ => format!(
                "ÉCHEC : voix de ce processus présente {self_present} s, témoin présent {other_present} s sur {seconds} s"
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn report(
        r: &Run,
        reason: &str,
        elapsed: f64,
        cpu: measure::CpuUsage,
        memory_end: Option<(u64, u64)>,
        enc_stats: Option<EncoderStats>,
        decoder: Option<DecoderSummary>,
        replaced_unrendered: Option<u64>,
    ) {
        let args = &r.args;
        let s = &r.shared;
        let c = &s.counters;
        let l = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let accepted = l(&c.accepted);
        let submitted = l(&c.submitted);
        let encoded = l(&c.encoded);
        let decoded = l(&c.decoded);
        let displayed = l(&c.displayed);
        let slices = c.slices.lock().map(|s| *s).unwrap_or_default();
        let (mut cap_enc, mut cap_arrival) = (Vec::new(), Vec::new());
        // Toutes les images numérotées (converties), envoyées ou non.
        let numbered = r.ctx.get().lock().map_or(submitted, |c| c.next_id);
        for id in 0..(numbered as usize).min(s.capture_ns.len()) {
            let cap = s.capture_ns[id].load(Ordering::Relaxed);
            let arr = s.arrival_ns[id].load(Ordering::Relaxed);
            let enc = s.encoded_ns[id].load(Ordering::Relaxed);
            if cap > 0 && enc > 0 {
                cap_enc.push(enc.saturating_sub(cap) as f64 / 1e6);
            }
            if cap > 0 && arr > 0 {
                cap_arrival.push(arr.saturating_sub(cap) as f64 / 1e6);
            }
        }
        let cap_enc = Stats::of(&cap_enc);
        let cap_arrival = Stats::of(&cap_arrival);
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
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let cpu_pct = cpu.seconds.map(|c| c / elapsed * 100.0);
        let convert_pct = (!c.thread_cpu_failed.load(Ordering::Relaxed))
            .then(|| l(&c.convert_cpu_us) as f64 / 1e6 / elapsed * 100.0);
        let kbps = l(&c.bytes) as f64 * 8.0 / elapsed / 1000.0;
        let per_s = |n: u64| n as f64 / elapsed;
        // WGC ne livre une image que si la source a changé : une source
        // trop calme donne moins d'images que visé, et un processeur bas
        // qui ne prouve rien. Le critère n'est mesuré qu'à 97 % du rythme.
        // Les images encodées comptent aussi : une image acceptée peut être
        // jetée ensuite (anneau plein, conversion, file, MFT).
        let accepted_fps = per_s(accepted);
        let encoded_fps = per_s(encoded);
        let full_rate =
            accepted_fps >= 0.97 * f64::from(args.fps) && encoded_fps >= 0.97 * f64::from(args.fps);
        let machine = measure::machine();
        let first_error = c.first_error.lock().ok().and_then(|e| e.clone());
        let last_size = c.last_size.lock().map(|s| *s).unwrap_or_default();

        // Son.
        let seconds = s
            .analyzer
            .lock()
            .map(|a| a.seconds.clone())
            .unwrap_or_default();
        // La première seconde (démarrage des flux) n'est pas jugée.
        let judged: Vec<_> = seconds.iter().skip(1).copied().collect();
        let self_present = judged.iter().filter(|x| x.self_present()).count();
        let other_present = judged.iter().filter(|x| x.other_present()).count();
        let with_sound = judged.iter().filter(|x| x.rms_db > -60.0).count();
        let tone_frames = s.self_tone_frames.load(Ordering::Relaxed);
        let witness_frames = audio::witness_frames(std::process::id());
        // Lu : le fichier temporaire du témoin n'a plus d'usage (le témoin
        // le supprime aussi en voyant ce processus finir).
        audio::remove_witness_file(std::process::id());
        let verdict = if args.sender_only {
            "non jugé (--sender-only : pas de tonalités)".to_string()
        } else if r.audio_thread.is_none() {
            r.audio_status.clone()
        } else {
            audio_verdict(
                r.audio_target,
                tone_frames,
                judged.len(),
                self_present,
                other_present,
                with_sound,
            )
        };
        let max_rms = judged
            .iter()
            .map(|x| x.rms_db)
            .fold(f64::NEG_INFINITY, f64::max);
        let (dec_d3d, dec_gpu, dec_changes) = match decoder {
            Some((d, g, ch)) => (Some(d), g, Some(ch)),
            None => (None, None, None),
        };

        println!();
        println!(
            "=== T21 windows_capture : {} — {}x{}, {} i/s, fin : {reason} ({elapsed:.1} s) ===",
            if args.sender_only {
                "partageur seul"
            } else {
                "boucle locale"
            },
            args.width,
            args.height,
            args.fps
        );
        println!("machine : {machine}");
        println!("périphérique D3D11 : {}", r.adapter);
        println!(
            "source : {} ; dernière taille capturée {}x{}",
            r.source, last_size.0, last_size.1
        );
        println!("capture : {}", r.applied.join(", "));
        println!(
            "encodeur PRIS : {} — {} ; {} ; entrée {} ; réglages : {}",
            r.info.name,
            if r.info.hardware {
                "MATÉRIEL"
            } else {
                "LOGICIEL"
            },
            if r.info.async_mft {
                "MFT asynchrone"
            } else {
                "MFT synchrone"
            },
            if r.gpu_input {
                "textures GPU"
            } else {
                "mémoire (relecture)"
            },
            r.info.settings.join(" ; ")
        );
        if !r.info.rejected.is_empty() {
            println!("encodeurs écartés : {}", r.info.rejected.join(" | "));
        }
        if !args.sender_only {
            println!(
                "décodeur : gestionnaire D3D11 {}, sorties GPU (DXVA) {}, changements de format {}",
                json_bool(dec_d3d),
                json_bool(dec_gpu),
                dec_changes.map_or("non mesuré".into(), |v| v.to_string())
            );
        }
        println!(
            "images : arrivées {} ({:.2}/s), écartées par le rythme {}, acceptées {accepted} ({:.2}/s), envoyées {submitted}, encodées {encoded} ({:.2}/s), décodées {decoded}, affichées {displayed} ({:.2}/s)",
            l(&c.arrived),
            per_s(l(&c.arrived)),
            l(&c.skipped_pacing),
            per_s(accepted),
            per_s(encoded),
            per_s(displayed)
        );
        if !full_rate {
            println!(
                "ATTENTION : {accepted_fps:.2} images acceptées et {encoded_fps:.2} encodées par seconde, moins de 97 % des {} visées. Windows.Graphics.Capture ne livre une image que si la source change, et une image acceptée peut être jetée avant l'encodage : CRITÈRE NON MESURÉ (processeur et images par seconde non représentatifs). Refaire avec une vidéo ou un jeu en mouvement sur toute la source ; si les images sont jetées après acceptation, voir « images jetées ».",
                args.fps
            );
        }
        println!(
            "images jetées : anneau plein {}, erreurs de conversion {}, de relecture {}, file de l'encodeur {}, sautées par le MFT {}, erreurs de décodage {}, remplacées avant l'interface {}, remplacées avant dessin {}",
            l(&c.ring_full),
            l(&c.convert_errors),
            l(&c.readback_errors),
            l(&c.dropped_queue),
            l(&c.dropped_by_mft),
            l(&c.decode_errors),
            l(&c.mailbox_overwritten),
            replaced_unrendered.map_or("non mesuré".into(), |v| v.to_string())
        );
        println!(
            "erreurs de capture {}, réserve recréée {} fois, erreurs d'encodeur {}",
            l(&c.capture_errors),
            l(&c.pool_recreated),
            l(&c.encoder_errors)
        );
        println!(
            "{} ; images clés {} ; débit réel {kbps:.0} kbit/s",
            slices.text(encoded),
            l(&c.keyframes)
        );
        println!("délai capture → notre rappel : {}", cap_arrival.text());
        println!("délai capture → image encodée : {}", cap_enc.text());
        if !args.sender_only {
            println!(
                "délai capture → affichage (render : appel de `render` de GPUI, pas la présentation à l'écran) : {}",
                display.text()
            );
            println!("délai rappel → affichage (render) : {}", pipeline.text());
        }
        println!(
            "processeur du processus : {} % d'un cœur, soit {} % de la machine ({cores:.0} fils logiques ; le critère « < 10 % » n'est pas tranché ici : les deux chiffres sont donnés) ; dont rappel de capture (copie, conversion, envoi) {} % d'un cœur",
            text_opt(cpu_pct, ""),
            text_opt(cpu_pct.map(|p| p / cores), ""),
            text_opt(convert_pct, "")
        );
        println!("  {}", cpu.cycles_text(elapsed));
        if let (Some(a), Some(b)) = (r.memory_start, memory_end) {
            println!(
                "mémoire : ensemble de travail {} → {} Mio, privée {} → {} Mio",
                a.0 / 1048576,
                b.0 / 1048576,
                a.1 / 1048576,
                b.1 / 1048576
            );
        }
        if let Some(es) = &enc_stats {
            println!(
                "encodeur (interne) : erreurs d'entrée {}, refus temporaires {}, erreurs de sortie {}, changements de format {}, file max {}, vidage terminé {}",
                es.input_errors,
                es.not_accepting,
                es.output_errors,
                es.stream_changes,
                es.max_queue,
                es.drain_complete
            );
        }
        println!("son : {}", r.audio_status);
        println!(
            "son capturé : {} paquets, {} trames ({} s attendues à 48 kHz), silencieux {}, discontinuités {}, erreurs {} ; secondes analysées {} (première ignorée) ; 1234 Hz présente {self_present} s ; 777 Hz présente {other_present} s ; son > −60 dBFS {with_sound} s ; niveau max {}",
            l(&s.audio.packets),
            l(&s.audio.frames),
            l(&s.audio.frames) / u64::from(audio::CAPTURE_RATE),
            l(&s.audio.silent_packets),
            l(&s.audio.discontinuities),
            l(&s.audio.errors),
            seconds.len(),
            if max_rms.is_finite() {
                format!("{max_rms:.1} dBFS")
            } else {
                "non mesuré".into()
            }
        );
        println!(
            "tonalité de ce processus : {tone_frames} trames jouées ; témoin : {} ; trames jouées par le témoin : {}",
            r.witness,
            witness_frames.map_or("non lu".into(), |f| f.to_string())
        );
        println!("verdict son : {verdict}");
        if let Some(e) = &first_error {
            println!("première erreur : {e}");
        }
        println!(
            "→ critères T21 : encodage {}x{} à {} i/s avec moins de 10 % de processeur (--sender-only) — {} ; images du jeu (compteur du jeu) avec et sans partage ; son de la seule application.",
            args.width,
            args.height,
            args.fps,
            if full_rate {
                "rythme atteint, mesure valable"
            } else {
                "NON MESURÉ : rythme visé non atteint"
            }
        );

        let json = format!(
            concat!(
                "{{\"test\":\"capture\",\"machine\":{},\"measured\":true,\"sender_only\":{},\"adapter\":{},\"source\":{},\"source_pid\":{},",
                "\"width\":{},\"height\":{},\"fps_target\":{},\"accepted_fps\":{:.2},\"encoded_fps\":{:.2},\"criterion_measured\":{},\"duration_s\":{:.1},\"end\":{},\"capture_settings\":[{}],",
                "\"encoder\":{},\"encoder_hw\":{},\"encoder_async\":{},\"gpu_input\":{},\"encoder_settings\":[{}],\"encoders_rejected\":[{}],",
                "\"decoder_d3d\":{},\"decoder_gpu_output\":{},\"decoder_stream_changes\":{},",
                "\"arrived\":{},\"skipped_pacing\":{},\"accepted\":{},\"submitted\":{},\"encoded\":{},\"decoded\":{},\"displayed\":{},",
                "\"ring_full\":{},\"convert_errors\":{},\"readback_errors\":{},\"dropped_queue\":{},\"dropped_by_mft\":{},",
                "\"decode_errors\":{},\"mailbox_overwritten\":{},\"replaced_unrendered\":{},\"capture_errors\":{},\"pool_recreated\":{},",
                "\"encoder_errors\":{},\"slices\":{},\"keyframes\":{},",
                "\"kbps_real\":{:.0},\"capture_to_callback\":{},\"capture_to_encoded\":{},\"capture_to_render\":{},\"callback_to_render\":{},",
                "\"cpu_pct_one_core\":{},\"cpu_pct_machine\":{},\"callback_cpu_pct_one_core\":{},\"cores\":{},{},",
                "\"memory_start\":{},\"memory_end\":{},",
                "\"audio\":{{\"target\":{},\"status\":{},\"packets\":{},\"frames\":{},\"silent_packets\":{},\"discontinuities\":{},",
                "\"seconds\":{},\"self_present_s\":{},\"other_present_s\":{},\"with_sound_s\":{},\"self_tone_frames\":{},",
                "\"witness\":{},\"witness_frames\":{},\"verdict\":{}}},\"first_error\":{}}}"
            ),
            json_str(&machine),
            args.sender_only,
            json_str(&r.adapter),
            json_str(&r.source),
            r.source_pid.map_or("null".into(), |p| p.to_string()),
            args.width,
            args.height,
            args.fps,
            accepted_fps,
            encoded_fps,
            full_rate,
            elapsed,
            json_str(reason),
            r.applied
                .iter()
                .map(|x| json_str(x))
                .collect::<Vec<_>>()
                .join(","),
            json_str(&r.info.name),
            r.info.hardware,
            r.info.async_mft,
            r.gpu_input,
            r.info
                .settings
                .iter()
                .map(|x| json_str(x))
                .collect::<Vec<_>>()
                .join(","),
            r.info
                .rejected
                .iter()
                .map(|x| json_str(x))
                .collect::<Vec<_>>()
                .join(","),
            json_bool(dec_d3d),
            json_bool(dec_gpu),
            dec_changes.map_or("null".into(), |v| v.to_string()),
            l(&c.arrived),
            l(&c.skipped_pacing),
            accepted,
            submitted,
            encoded,
            decoded,
            displayed,
            l(&c.ring_full),
            l(&c.convert_errors),
            l(&c.readback_errors),
            l(&c.dropped_queue),
            l(&c.dropped_by_mft),
            l(&c.decode_errors),
            l(&c.mailbox_overwritten),
            replaced_unrendered.map_or("null".into(), |v| v.to_string()),
            l(&c.capture_errors),
            l(&c.pool_recreated),
            l(&c.encoder_errors),
            slices.json(encoded),
            l(&c.keyframes),
            kbps,
            cap_arrival.json(),
            cap_enc.json(),
            if args.sender_only {
                "null".into()
            } else {
                display.json()
            },
            if args.sender_only {
                "null".into()
            } else {
                pipeline.json()
            },
            json_opt(cpu_pct),
            json_opt(cpu_pct.map(|p| p / cores)),
            json_opt(convert_pct),
            cores,
            cpu.cycles_json(elapsed),
            r.memory_start
                .map_or("null".into(), |m| format!("[{},{}]", m.0, m.1)),
            memory_end.map_or("null".into(), |m| format!("[{},{}]", m.0, m.1)),
            r.audio_target
                .map_or("null".into(), |t| json_str(&t.label())),
            json_str(&r.audio_status),
            l(&s.audio.packets),
            l(&s.audio.frames),
            l(&s.audio.silent_packets),
            l(&s.audio.discontinuities),
            seconds.len(),
            self_present,
            other_present,
            with_sound,
            tone_frames,
            json_str(&r.witness),
            witness_frames.map_or("null".into(), |f| f.to_string()),
            json_str(&verdict),
            first_error.as_deref().map_or("null".into(), json_str),
        );
        measure::emit_json(&json, args.out.as_deref());
    }
}
