//! Prototype T21 (jetable, branche `proto/v1.2`) : encodage puis décodage
//! H.264 par Media Foundation d'images 1080p générées, sans écran ni
//! capture : ce qui vient de Media Foundation est ainsi séparé de ce qui
//! vient de Windows.Graphics.Capture (`windows_capture`).
//!
//! Chaîne : mire NV12 (celle de T20, numéro d'image en code-barres) →
//! texture NV12 du GPU (si l'encodeur accepte le périphérique D3D11, sinon
//! mémoire) → encodeur H.264 sans images B (matériel d'abord, logiciel
//! sinon) → octets Annex B (ce qui partirait sur le réseau) → décodeur
//! H.264 de Microsoft → NV12 en mémoire. Chaque image décodée est relue :
//! elle n'est comptée « vérifiée » que si elle porte le bon numéro.
//!
//! À la fin : récapitulatif texte puis une ligne `T21_JSON {...}` (aussi
//! ajoutée au fichier `--out`).
//!
//! ```text
//! windows_codec.exe --fps 30 --duration 300 --out t21.jsonl
//! ```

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
#[path = "macos_shared/pattern.rs"]
mod pattern;

#[cfg(not(windows))]
fn main() {
    eprintln!("windows_codec : prototype Windows seulement.");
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

    use clap::Parser;
    use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;

    use crate::d3d::{Gpu, Nv12Staging};
    use crate::h264::SliceCounts;
    use crate::measure::{
        self, ComGuard, SendCom, Stats, host_ns, json_bool, json_opt, json_str, text_opt,
    };
    use crate::mf::{
        EncodedFrame, EncoderChoice, EncoderConfig, EncoderEvent, EncoderHandle, EncoderInfo,
        EncoderStats, FrameData, InputFrame, MfGuard, Profile,
    };
    use crate::mf_decoder::{DecodedFrame, Decoder, DecoderSummary};
    use crate::pattern::{BAR, BARCODE_BITS, Noise, Pattern};

    /// Prototype T21 : encodage et décodage Media Foundation d'images générées.
    #[derive(Parser, Debug, Clone)]
    struct Args {
        /// Images par seconde (30 ou 60).
        #[arg(long, default_value_t = 30)]
        fps: u32,
        /// Durée de la mesure, en secondes.
        #[arg(long, default_value_t = 300)]
        duration: u64,
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
        /// Débit moyen visé (défaut : 4000 à 30 i/s, 6000 à 60 i/s).
        #[arg(long)]
        bitrate_kbps: Option<u32>,
        /// Encodeur : matériel d'abord (auto), matériel seul, logiciel seul.
        #[arg(long, value_enum, default_value_t = EncoderChoice::Auto)]
        encoder: EncoderChoice,
        #[arg(long, value_enum, default_value_t = Profile::High)]
        profile: Profile,
        /// Images en mémoire : l'encodeur ne reçoit pas le périphérique D3D11.
        #[arg(long)]
        cpu_input: bool,
        /// Décodeur sans le GPU (pas de DXVA).
        #[arg(long)]
        sw_decoder: bool,
        /// Encodage seul : octets jetés, ni décodage ni vérification (le
        /// processeur mesuré est alors celui de l'encodeur et de la mire).
        #[arg(long)]
        encode_only: bool,
        /// Pavé de 640 × 360 renouvelé à chaque image, pour que la mire ne
        /// soit pas trivialement compressible.
        #[arg(long, value_enum, default_value_t = Noise::Blocks)]
        noise: Noise,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    #[derive(Default)]
    struct Counters {
        generated: AtomicU64,
        producer_late: AtomicU64,
        submit_failed: AtomicU64,
        ring_full: AtomicU64,
        upload_errors: AtomicU64,
        encoded: AtomicU64,
        dropped_queue: AtomicU64,
        dropped_by_mft: AtomicU64,
        encoder_errors: AtomicU64,
        keyframes: AtomicU64,
        idr: AtomicU64,
        bytes: AtomicU64,
        decode_errors: AtomicU64,
        decoded: AtomicU64,
        decoded_verified: AtomicU64,
        decoded_wrong: AtomicU64,
        decoded_out_of_order: AtomicU64,
        last_decoded: AtomicU64,
        chroma_ok: AtomicU64,
        chroma_bad: AtomicU64,
        generation_cpu_us: AtomicU64,
        upload_cpu_us: AtomicU64,
        thread_cpu_failed: AtomicBool,
        slices: Mutex<SliceCounts>,
        first_error: Mutex<Option<String>>,
    }

    struct Timeline {
        submit: Vec<AtomicU64>,
        encoded: Vec<AtomicU64>,
        decoded: Vec<AtomicU64>,
    }

    impl Timeline {
        fn new(capacity: usize) -> Self {
            let make = || (0..capacity).map(|_| AtomicU64::new(0)).collect();
            Self {
                submit: make(),
                encoded: make(),
                decoded: make(),
            }
        }

        fn set(slots: &[AtomicU64], id: u64, ns: u64) {
            if let Some(slot) = slots.get(id as usize) {
                slot.store(ns, Ordering::Relaxed);
            }
        }
    }

    struct Shared {
        counters: Counters,
        timeline: Timeline,
        stop: AtomicBool,
    }

    fn note_error(shared: &Shared, text: String) {
        shared
            .counters
            .encoder_errors
            .fetch_add(1, Ordering::Relaxed);
        if let Ok(mut first) = shared.counters.first_error.lock()
            && first.is_none()
        {
            eprintln!("{text}");
            *first = Some(text);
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
            EncoderEvent::Error(text) => note_error(shared, text),
            EncoderEvent::Frame(frame) => {
                c.encoded.fetch_add(1, Ordering::Relaxed);
                c.bytes
                    .fetch_add(frame.data.len() as u64, Ordering::Relaxed);
                if frame.keyframe {
                    c.keyframes.fetch_add(1, Ordering::Relaxed);
                }
                if frame.idr {
                    c.idr.fetch_add(1, Ordering::Relaxed);
                }
                if let Ok(mut s) = c.slices.lock() {
                    s.add(&frame.slices);
                }
                Timeline::set(&shared.timeline.encoded, frame.id, frame.encoded_ns);
                if let Ok(guard) = tx.lock()
                    && let Some(tx) = guard.as_ref()
                {
                    let _ = tx.send(frame);
                }
            }
        }
    }

    /// Relit le numéro incrusté (plan Y, pas = largeur).
    fn read_barcode(y: &[u8], width: usize) -> Option<u64> {
        let mut v = 0u64;
        for bit in 0..BARCODE_BITS {
            let x = BAR + bit * BAR + BAR / 2;
            if *y.get(BAR * width + x)? > 128 {
                v |= 1 << bit;
            }
        }
        Some(v)
    }

    /// Barres de la mire (Y, U, V), comme dans `pattern.rs`.
    const BARS: [(u8, u8, u8); 8] = [
        (180, 128, 128),
        (168, 44, 136),
        (145, 147, 44),
        (133, 63, 52),
        (63, 193, 204),
        (51, 109, 212),
        (28, 212, 120),
        (16, 128, 128),
    ];

    /// Contrôle du plan UV (sa position dans le tampon décodé) : chroma
    /// neutre sur la bande du code-barres, couleur attendue d'une barre aux
    /// trois quarts de la largeur, sur la 2e ligne de chroma.
    fn chroma_matches(frame: &DecodedFrame, width: usize, index: u64) -> bool {
        let row = 2;
        let near = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs() <= 24;
        let at = |x: usize| {
            let i = row * width + (x & !1);
            frame.uv.get(i).copied().zip(frame.uv.get(i + 1).copied())
        };
        let Some((u0, v0)) = at(BAR) else {
            return false;
        };
        let x = width * 3 / 4 + 16;
        let Some((u1, v1)) = at(x) else { return false };
        let offset = ((index as usize) * 8) % width;
        let (_, eu, ev) = BARS[((x & !1) + offset) % width * 8 / width];
        near(u0, 128) && near(v0, 128) && near(u1, eu) && near(v1, ev)
    }

    fn on_decoded(shared: &Shared, width: usize, frame: DecodedFrame) {
        let c = &shared.counters;
        c.decoded.fetch_add(1, Ordering::Relaxed);
        let previous = c.last_decoded.swap(frame.id, Ordering::Relaxed);
        if frame.id != 0 && frame.id <= previous {
            c.decoded_out_of_order.fetch_add(1, Ordering::Relaxed);
        }
        match read_barcode(&frame.y, width) {
            Some(read) if read == frame.id & ((1 << BARCODE_BITS) - 1) => {
                c.decoded_verified.fetch_add(1, Ordering::Relaxed);
                Timeline::set(&shared.timeline.decoded, frame.id, frame.decoded_ns);
            }
            Some(read) => {
                c.decoded_wrong.fetch_add(1, Ordering::Relaxed);
                if c.decoded_wrong.load(Ordering::Relaxed) <= 5 {
                    eprintln!("image {} décodée porte le numéro {read}", frame.id);
                }
            }
            None => {
                c.decoded_wrong.fetch_add(1, Ordering::Relaxed);
            }
        }
        if chroma_matches(&frame, width, frame.id) {
            c.chroma_ok.fetch_add(1, Ordering::Relaxed);
        } else {
            c.chroma_bad.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn add_cpu(c: &Counters, counter: &AtomicU64, before: Option<Duration>) {
        match before.zip(measure::thread_cpu_time()) {
            Some((a, b)) => {
                counter.fetch_add(b.saturating_sub(a).as_micros() as u64, Ordering::Relaxed);
            }
            None => c.thread_cpu_failed.store(true, Ordering::Relaxed),
        }
    }

    /// Fil producteur : mire au rythme demandé, envoyée à l'encodeur.
    fn producer(
        args: &Args,
        shared: &Shared,
        encoder: &EncoderHandle,
        gpu: Option<&Gpu>,
    ) -> anyhow::Result<()> {
        let (w, h) = (args.width as usize, args.height as usize);
        // Anneau de textures NV12 ; un emplacement n'est réutilisé que
        // quand l'encodeur a rendu l'image qu'il portait.
        let staging = gpu
            .map(|g| Nv12Staging::new(g, args.width, args.height))
            .transpose()?;
        let mut ring: Vec<(ID3D11Texture2D, Arc<()>)> = Vec::new();
        if let Some(g) = gpu {
            for _ in 0..8 {
                ring.push((
                    g.texture(args.width, args.height, DXGI_FORMAT_NV12, false)?,
                    Arc::new(()),
                ));
            }
        }
        let mut pattern = Pattern::new(w, h, args.noise);
        let period = Duration::from_secs_f64(1.0 / f64::from(args.fps));
        let c = &shared.counters;
        let mut next = Instant::now();
        let mut index = 0u64;
        let mut buf = vec![0u8; w * h * 3 / 2];
        while !shared.stop.load(Ordering::Relaxed) {
            let before = measure::thread_cpu_time();
            // SAFETY: plans Y (h lignes de w) puis UV (h/2 lignes de w)
            // dans un tampon de w × h × 3/2 octets.
            unsafe {
                let base = buf.as_mut_ptr();
                pattern.render(index, base, w, base.add(w * h), w);
            }
            add_cpu(c, &c.generation_cpu_us, before);
            let data = match (&staging, ring.is_empty()) {
                (Some(staging), false) => {
                    let before = measure::thread_cpu_time();
                    let slot = ring.iter().find(|(_, hold)| Arc::strong_count(hold) == 1);
                    let result = match slot {
                        None => {
                            c.ring_full.fetch_add(1, Ordering::Relaxed);
                            None
                        }
                        Some((texture, hold)) => match staging.upload(&buf, texture) {
                            Ok(()) => Some((
                                // SAFETY: texture du périphérique
                                // partagé, libre de fil.
                                FrameData::Gpu(unsafe { SendCom::new(texture.clone()) }),
                                Some(hold.clone()),
                            )),
                            Err(e) => {
                                c.upload_errors.fetch_add(1, Ordering::Relaxed);
                                note_error(shared, format!("envoi au GPU : {e:#}"));
                                None
                            }
                        },
                    };
                    add_cpu(c, &c.upload_cpu_us, before);
                    result
                }
                _ => Some((FrameData::Cpu(buf.clone()), None)),
            };
            if let Some((data, hold)) = data {
                Timeline::set(&shared.timeline.submit, index, host_ns());
                if !encoder.submit(InputFrame {
                    id: index,
                    data,
                    hold,
                }) {
                    c.submit_failed.fetch_add(1, Ordering::Relaxed);
                }
            }
            c.generated.fetch_add(1, Ordering::Relaxed);
            index += 1;
            next += period;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                c.producer_late.fetch_add(1, Ordering::Relaxed);
                next = now;
            }
        }
        Ok(())
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        anyhow::ensure!(args.fps == 30 || args.fps == 60, "--fps : 30 ou 60");
        anyhow::ensure!(
            args.width >= 1280 && args.height >= 720 && args.width % 2 == 0 && args.height % 2 == 0,
            "--width ≥ 1280 et --height ≥ 720, pairs"
        );
        let _com = ComGuard::mta();
        let _mf = MfGuard::start()?;
        let bitrate_bps = args
            .bitrate_kbps
            .unwrap_or(if args.fps == 60 { 6000 } else { 4000 })
            * 1000;
        let capacity = (args.duration as usize + 10) * args.fps as usize;
        let shared = Arc::new(Shared {
            counters: Counters::default(),
            timeline: Timeline::new(capacity),
            stop: AtomicBool::new(false),
        });
        let gpu = match Gpu::new() {
            Ok(g) => Some(g),
            Err(e) => {
                eprintln!(
                    "pas de périphérique D3D11 matériel ({e:#}) : encodeur et décodeur en mémoire"
                );
                None
            }
        };
        let adapter = gpu.as_ref().map(|g| g.adapter.clone());

        // Décodeur : son propre fil, alimenté par les seuls octets encodés.
        let (tx, rx) = mpsc::channel::<EncodedFrame>();
        let tx = Arc::new(Mutex::new((!args.encode_only).then_some(tx)));
        let (dec_done_tx, dec_done_rx) = mpsc::sync_channel::<anyhow::Result<DecoderSummary>>(1);
        let decoder_thread = {
            let shared = shared.clone();
            let width = args.width as usize;
            // SAFETY: périphérique D3D11 libre de fil.
            let dec_gpu = unsafe { SendCom::new(if args.sw_decoder { None } else { gpu.clone() }) };
            let (w, h, fps) = (args.width, args.height, args.fps);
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
                                if shared.counters.decode_errors.load(Ordering::Relaxed) <= 5 {
                                    eprintln!("décodage de l'image {} : {e:#}", frame.id);
                                }
                            }
                            for d in out.drain(..) {
                                on_decoded(&shared, width, d);
                            }
                        }
                        let _ = decoder.flush(&mut out);
                        for d in out.drain(..) {
                            on_decoded(&shared, width, d);
                        }
                        Ok(decoder.summary())
                    })();
                    let _ = dec_done_tx.send(result);
                })?
        };

        let config = EncoderConfig {
            width: args.width,
            height: args.height,
            fps: args.fps,
            bitrate_bps,
            profile: args.profile,
            gop: args.fps * 10,
        };
        let sink_shared = shared.clone();
        let sink_tx = tx.clone();
        // `--cpu-input` : l'encodeur ne reçoit pas le périphérique D3D11.
        let encoder = EncoderHandle::spawn(
            if args.cpu_input { None } else { gpu.clone() },
            config,
            args.encoder,
            Box::new(move |event| on_encoded(&sink_shared, &sink_tx, event)),
        )?;
        let info = encoder.info.clone();
        let gpu_input = info.d3d && !args.cpu_input;
        println!(
            "encodeur : {} ({}, {}, entrée {})",
            info.name,
            if info.hardware {
                "matériel"
            } else {
                "logiciel"
            },
            if info.async_mft {
                "asynchrone"
            } else {
                "synchrone"
            },
            if gpu_input {
                "textures GPU"
            } else {
                "mémoire"
            }
        );

        // Début de la mesure : encodeur prêt (sa création n'est pas comptée).
        let cpu_start = measure::process_cpu_time();
        let started = Instant::now();
        let producer_thread = {
            let args = args.clone();
            let shared = shared.clone();
            // SAFETY: périphérique D3D11 libre de fil.
            let gpu = unsafe { SendCom::new(if gpu_input { gpu.clone() } else { None }) };
            std::thread::Builder::new()
                .name("producteur".into())
                .spawn(move || {
                    let gpu = gpu;
                    if let Err(e) = producer(&args, &shared, &encoder, gpu.get().as_ref()) {
                        note_error(&shared, format!("producteur : {e:#}"));
                    }
                    encoder
                })?
        };

        let deadline = started + Duration::from_secs(args.duration);
        while Instant::now() < deadline {
            std::thread::sleep(
                Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now())),
            );
            let s = started.elapsed().as_secs();
            if s > 0 && s.is_multiple_of(30) {
                let c = &shared.counters;
                eprintln!(
                    "{s} s : générées {}, encodées {}, décodées vérifiées {}",
                    c.generated.load(Ordering::Relaxed),
                    c.encoded.load(Ordering::Relaxed),
                    c.decoded_verified.load(Ordering::Relaxed)
                );
            }
        }
        let elapsed = started.elapsed().as_secs_f64();
        let cpu_end = measure::process_cpu_time();
        let memory = measure::process_memory();
        shared.stop.store(true, Ordering::Relaxed);
        let encoder = producer_thread
            .join()
            .map_err(|_| anyhow::anyhow!("le producteur a paniqué"))?;
        let enc_stats = encoder.finish(Duration::from_secs(5));
        if let Ok(mut guard) = tx.lock() {
            guard.take();
        }
        let decoder = dec_done_rx.recv_timeout(Duration::from_secs(5));
        let _ = decoder_thread;
        let decoder = match decoder {
            Ok(Ok(d)) => Some(d),
            Ok(Err(e)) => {
                eprintln!("décodeur : {e:#}");
                None
            }
            Err(_) => None,
        };

        report(&Report {
            args: &args,
            bitrate_bps,
            shared: &shared,
            elapsed,
            cpu: cpu_start
                .zip(cpu_end)
                .map(|(a, b)| b.saturating_sub(a).as_secs_f64()),
            memory,
            info: &info,
            gpu_input,
            adapter,
            enc_stats,
            decoder,
        });
        Ok(())
    }

    struct Report<'a> {
        args: &'a Args,
        bitrate_bps: u32,
        shared: &'a Shared,
        elapsed: f64,
        cpu: Option<f64>,
        memory: Option<(u64, u64)>,
        info: &'a EncoderInfo,
        gpu_input: bool,
        adapter: Option<String>,
        enc_stats: Option<EncoderStats>,
        /// (gestionnaire D3D accepté, sorties GPU, changements de flux).
        decoder: Option<DecoderSummary>,
    }

    fn report(r: &Report) {
        let args = r.args;
        let c = &r.shared.counters;
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let generated = load(&c.generated);
        let encoded = load(&c.encoded);
        let verified = load(&c.decoded_verified);
        let slices = c.slices.lock().map(|s| *s).unwrap_or_default();
        // Sans décodage, « perdues » n'a pas de sens : non mesuré.
        let lost = (!args.encode_only).then(|| generated.saturating_sub(verified));
        let elapsed = r.elapsed;

        let t = &r.shared.timeline;
        let (mut enc_ms, mut dec_ms, mut total_ms) = (Vec::new(), Vec::new(), Vec::new());
        for id in 0..(generated as usize).min(t.submit.len()) {
            let s = t.submit[id].load(Ordering::Relaxed);
            let e = t.encoded[id].load(Ordering::Relaxed);
            let d = t.decoded[id].load(Ordering::Relaxed);
            if s > 0 && e > 0 {
                enc_ms.push(e.saturating_sub(s) as f64 / 1e6);
            }
            if e > 0 && d > 0 {
                dec_ms.push(d.saturating_sub(e) as f64 / 1e6);
            }
            if s > 0 && d > 0 {
                total_ms.push(d.saturating_sub(s) as f64 / 1e6);
            }
        }
        let (encode, decode, total) =
            (Stats::of(&enc_ms), Stats::of(&dec_ms), Stats::of(&total_ms));
        let thread_ok = !c.thread_cpu_failed.load(Ordering::Relaxed);
        let generation = thread_ok.then(|| load(&c.generation_cpu_us) as f64 / 1e6);
        let upload = thread_ok.then(|| load(&c.upload_cpu_us) as f64 / 1e6);
        let pct = |secs: f64| secs / elapsed * 100.0;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let cpu_pct = r.cpu.map(pct);
        let cpu_wo_gen = r.cpu.zip(generation).map(|(a, g)| pct(a - g));
        let cpu_wo_gen_upload = r
            .cpu
            .zip(generation)
            .zip(upload)
            .map(|((a, g), u)| pct(a - g - u));
        let fps_real = verified as f64 / elapsed;
        let expected = (elapsed * f64::from(args.fps)).round() as u64;
        let kbps = load(&c.bytes) as f64 * 8.0 / elapsed / 1000.0;
        let machine = measure::machine();
        let first_error = c.first_error.lock().ok().and_then(|e| e.clone());
        let (dec_d3d, dec_gpu, dec_changes) = match r.decoder {
            Some((d3d, gpu, changes)) => (Some(d3d), gpu, Some(changes)),
            None => (None, None, None),
        };
        let es = r.enc_stats.clone();

        println!();
        println!(
            "=== T21 windows_codec : {}x{}, {} i/s, {} kbit/s visés, profil {:?}, pavé {:?} ===",
            args.width,
            args.height,
            args.fps,
            r.bitrate_bps / 1000,
            args.profile,
            args.noise
        );
        println!("machine : {machine}");
        println!(
            "périphérique D3D11 : {}",
            r.adapter.clone().unwrap_or_else(|| "aucun".into())
        );
        println!("durée {elapsed:.1} s (demandée {} s)", args.duration);
        println!(
            "encodeur PRIS : {} — {} ; {} ; entrée {} (choix demandé : {:?})",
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
                "mémoire"
            },
            args.encoder
        );
        println!(
            "encodeurs trouvés : {}",
            r.info
                .found
                .iter()
                .map(|(n, hw)| format!("{n} ({})", if *hw { "matériel" } else { "logiciel" }))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if !r.info.rejected.is_empty() {
            println!("encodeurs écartés : {}", r.info.rejected.join(" | "));
        }
        println!("réglages : {}", r.info.settings.join(" ; "));
        println!(
            "décodeur : Microsoft H.264, gestionnaire D3D11 {}, sorties en textures GPU (DXVA) {}, changements de format {}",
            json_bool(dec_d3d),
            json_bool(dec_gpu),
            dec_changes.map_or("non mesuré".into(), |v| v.to_string())
        );
        println!(
            "images générées {generated}, encodées {encoded} (jetées file pleine {}, sautées par le MFT {}, anneau plein {}, erreurs d'envoi au GPU {}), décodées {} dont vérifiées {verified} (mauvais numéro {}, erreurs {}), hors ordre {}",
            load(&c.dropped_queue),
            load(&c.dropped_by_mft),
            load(&c.ring_full),
            load(&c.upload_errors),
            load(&c.decoded),
            load(&c.decoded_wrong),
            load(&c.decode_errors),
            load(&c.decoded_out_of_order)
        );
        println!(
            "images perdues (générées − décodées vérifiées) : {} ; échéances manquées par le générateur : {} ; chroma conforme {} / non conforme {}",
            lost.map_or("non mesuré (--encode-only)".into(), |v| v.to_string()),
            load(&c.producer_late),
            load(&c.chroma_ok),
            load(&c.chroma_bad)
        );
        println!(
            "images attendues à {} i/s : {expected} ; images par seconde décodées : {fps_real:.2}",
            args.fps
        );
        println!(
            "tranches : I {}, P {}, B {}, autres {}, illisibles {} ; images clés {} (IDR {})",
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            slices.unparsed,
            load(&c.keyframes),
            load(&c.idr)
        );
        println!("débit réel : {kbps:.0} kbit/s");
        println!("délai encodage (envoi → image encodée) : {}", encode.text());
        println!(
            "délai décodage (image encodée → image décodée) : {}",
            decode.text()
        );
        println!("délai encodage + décodage : {}", total.text());
        println!(
            "processeur du processus : {} % d'un cœur, soit {} % de la machine ({:.0} fils logiques) ; hors mire {} % d'un cœur ; hors mire et envoi au GPU {} % d'un cœur",
            text_opt(cpu_pct, ""),
            text_opt(cpu_pct.map(|p| p / cores), ""),
            cores,
            text_opt(cpu_wo_gen, ""),
            text_opt(cpu_wo_gen_upload, "")
        );
        println!(
            "  ({})",
            if args.encode_only {
                "--encode-only : ni décodage ni vérification ; images décodées et perdues sans objet"
            } else {
                "décodage et relecture en mémoire inclus ; --encode-only pour l'encodeur seul"
            }
        );
        if let Some((ws, private)) = r.memory {
            println!(
                "mémoire à la fin : ensemble de travail {} Mio, privée {} Mio",
                ws / 1048576,
                private / 1048576
            );
        }
        if let Some(es) = &es {
            println!(
                "encodeur (interne) : erreurs d'entrée {}, refus temporaires {}, erreurs de sortie {}, changements de format {}, file max {}, vidage terminé {}",
                es.input_errors,
                es.not_accepting,
                es.output_errors,
                es.stream_changes,
                es.max_queue,
                es.drain_complete
            );
        } else {
            println!("encodeur (interne) : non mesuré (fin non rendue en 5 s)");
        }
        if let Some(e) = &first_error {
            println!("première erreur : {e}");
        }
        println!(
            "→ critère T21 : encodage {}x{} à {} i/s avec moins de 10 % de processeur (voir windows_capture --sender-only pour la mesure de référence).",
            args.width, args.height, args.fps
        );

        let json = format!(
            concat!(
                "{{\"test\":\"codec\",\"encode_only\":{},\"machine\":{},\"adapter\":{},\"width\":{},\"height\":{},\"fps_target\":{},",
                "\"bitrate_target_kbps\":{},\"profile\":\"{:?}\",\"noise\":\"{:?}\",\"duration_s\":{:.1},",
                "\"encoder\":{},\"encoder_hw\":{},\"encoder_async\":{},\"gpu_input\":{},\"encoder_choice\":\"{:?}\",",
                "\"encoder_settings\":[{}],\"encoders_rejected\":[{}],\"encoders_found\":[{}],",
                "\"decoder_d3d\":{},\"decoder_gpu_output\":{},\"decoder_stream_changes\":{},",
                "\"generated\":{},\"encoded\":{},\"dropped_queue\":{},\"dropped_by_mft\":{},\"ring_full\":{},",
                "\"upload_errors\":{},\"decoded\":{},\"decoded_verified\":{},\"decoded_wrong\":{},\"decode_errors\":{},",
                "\"decoded_out_of_order\":{},\"chroma_ok\":{},\"chroma_bad\":{},\"lost\":{},\"producer_late\":{},",
                "\"expected\":{},\"fps_decoded\":{:.2},",
                "\"slices\":{{\"i\":{},\"p\":{},\"b\":{},\"other\":{},\"unparsed\":{}}},\"keyframes\":{},\"idr\":{},",
                "\"kbps_real\":{:.0},\"encode_latency\":{},\"decode_latency\":{},\"total_latency\":{},",
                "\"cpu_pct_one_core\":{},\"cpu_pct_without_generation\":{},\"cpu_pct_without_generation_upload\":{},",
                "\"memory_ws_bytes\":{},\"memory_private_bytes\":{},\"first_error\":{}}}"
            ),
            args.encode_only,
            json_str(&machine),
            r.adapter.as_deref().map_or("null".into(), json_str),
            args.width,
            args.height,
            args.fps,
            r.bitrate_bps / 1000,
            args.profile,
            args.noise,
            elapsed,
            json_str(&r.info.name),
            r.info.hardware,
            r.info.async_mft,
            r.gpu_input,
            args.encoder,
            r.info
                .settings
                .iter()
                .map(|s| json_str(s))
                .collect::<Vec<_>>()
                .join(","),
            r.info
                .rejected
                .iter()
                .map(|s| json_str(s))
                .collect::<Vec<_>>()
                .join(","),
            r.info
                .found
                .iter()
                .map(|(n, hw)| format!("{{\"name\":{},\"hw\":{hw}}}", json_str(n)))
                .collect::<Vec<_>>()
                .join(","),
            json_bool(dec_d3d),
            json_bool(dec_gpu),
            dec_changes.map_or("null".into(), |v| v.to_string()),
            generated,
            encoded,
            load(&c.dropped_queue),
            load(&c.dropped_by_mft),
            load(&c.ring_full),
            load(&c.upload_errors),
            load(&c.decoded),
            verified,
            load(&c.decoded_wrong),
            load(&c.decode_errors),
            load(&c.decoded_out_of_order),
            load(&c.chroma_ok),
            load(&c.chroma_bad),
            lost.map_or("null".into(), |v| v.to_string()),
            load(&c.producer_late),
            expected,
            fps_real,
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            slices.unparsed,
            load(&c.keyframes),
            load(&c.idr),
            kbps,
            encode.json(),
            decode.json(),
            total.json(),
            json_opt(cpu_pct),
            json_opt(cpu_wo_gen),
            json_opt(cpu_wo_gen_upload),
            r.memory.map_or("null".into(), |m| m.0.to_string()),
            r.memory.map_or("null".into(), |m| m.1.to_string()),
            first_error.as_deref().map_or("null".into(), json_str),
        );
        measure::emit_json(&json, args.out.as_deref());
    }
}
