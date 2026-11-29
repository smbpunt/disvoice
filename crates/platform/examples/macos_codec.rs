//! Prototype T20 (jetable, branche `proto/v1.2`) : encodage puis décodage
//! H.264 par VideoToolbox d'images 1080p générées, sans écran ni
//! autorisation.
//!
//! Chaîne : mire NV12 (dans le pool de tampons de l'encodeur) → encodeur
//! matériel H.264 sans images B → octets AVCC + SPS/PPS (ce qui partirait sur
//! le réseau) → décodeur reconstruit depuis ces seuls octets → image NV12.
//! Chaque image porte son numéro en code-barres, relu après décodage : une
//! image n'est comptée décodée que si c'est la bonne.
//!
//! À la fin : récapitulatif texte puis une ligne `T20_JSON {...}` (aussi
//! ajoutée au fichier `--out`).
//!
//! ```text
//! cargo run --release -p disvoice-platform --example macos_codec -- --fps 30 --duration 300
//! ```

#[cfg(target_os = "macos")]
#[path = "macos_shared/measure.rs"]
mod measure;
#[cfg(target_os = "macos")]
#[path = "macos_shared/vt.rs"]
mod vt;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_codec : prototype macOS seulement.");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use clap::{Parser, ValueEnum};
    use objc2_core_foundation::CFRetained;
    use objc2_core_video::{
        CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
        CVPixelBufferLockFlags, CVPixelBufferPool, CVPixelBufferUnlockBaseAddress,
    };

    use crate::measure::{self, HelperSnapshot, Stats, host_ns, json_opt, text_opt};
    use crate::vt::{self, DecodeEvent, Decoder, EncodeEvent, EncodedFrame, Encoder, SliceCounts};

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum RateControl {
        /// `EnableLowLatencyRateControl` (visioconférence).
        LowLatency,
        /// Régulation de débit ordinaire.
        Normal,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum Noise {
        /// Pas de pavé.
        None,
        /// Carrés de 4 × 4 pixels de gris aléatoire.
        Blocks,
        /// Bruit blanc pixel par pixel (incompressible).
        White,
    }

    /// Prototype T20 : encodage et décodage VideoToolbox d'images générées.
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
        #[arg(long, value_enum, default_value_t = RateControl::LowLatency)]
        rate_control: RateControl,
        /// Pavé de 640 × 360 renouvelé à chaque image, pour que la mire ne
        /// soit pas trivialement compressible.
        #[arg(long, value_enum, default_value_t = Noise::Blocks)]
        noise: Noise,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    // -----------------------------------------------------------------------
    // Mire et code-barres
    // -----------------------------------------------------------------------

    /// Bits du numéro d'image incrustés en haut à gauche.
    const BARCODE_BITS: usize = 24;
    /// Côté d'un bit, en pixels (pair).
    const BAR: usize = 32;

    struct Pattern {
        width: usize,
        height: usize,
        bars_y: Vec<u8>,
        bars_uv: Vec<u8>,
        noise: Noise,
        rng: u64,
    }

    /// Pavé de bruit, en bas à droite (loin du code-barres).
    const NOISE_W: usize = 640;
    const NOISE_H: usize = 360;

    impl Pattern {
        fn new(width: usize, height: usize, noise: Noise) -> Self {
            // Huit barres de couleur (Y, U, V), lignes doublées pour que le
            // défilement soit une simple copie.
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
            let mut bars_y = vec![0; width * 2];
            let mut bars_uv = vec![0; width * 2];
            for x in 0..width * 2 {
                let (y, u, v) = BARS[(x % width) * 8 / width];
                bars_y[x] = y;
                if x % 2 == 0 {
                    bars_uv[x] = u;
                    bars_uv[x + 1] = v;
                }
            }
            Self {
                width,
                height,
                bars_y,
                bars_uv,
                noise,
                rng: 0x9e37_79b9_7f4a_7c15,
            }
        }

        /// Dessine l'image `index` dans un tampon NV12 verrouillé.
        ///
        /// # Safety
        ///
        /// `y` et `uv` pointent sur des plans de `height` (resp. `height/2`)
        /// lignes de `y_stride` (resp. `uv_stride`) ≥ `width` octets.
        unsafe fn render(
            &mut self,
            index: u64,
            y: *mut u8,
            y_stride: usize,
            uv: *mut u8,
            uv_stride: usize,
        ) {
            let (w, h) = (self.width, self.height);
            let offset = ((index as usize) * 8) % w;
            // SAFETY: bornes garanties par l'appelant.
            unsafe {
                for row in 0..h {
                    std::ptr::copy_nonoverlapping(
                        self.bars_y[offset..].as_ptr(),
                        y.add(row * y_stride),
                        w,
                    );
                }
                for row in 0..h / 2 {
                    std::ptr::copy_nonoverlapping(
                        self.bars_uv[offset..].as_ptr(),
                        uv.add(row * uv_stride),
                        w,
                    );
                }
                // Carré blanc qui rebondit.
                let side = h / 8;
                let bounce = |t: u64, span: u64| {
                    let p = t % (2 * span);
                    if p < span { p } else { 2 * span - p }
                };
                let sx = (bounce(index * 7, (w - side) as u64) as usize) & !1;
                let sy = (bounce(index * 5, (h - side) as u64) as usize) & !1;
                self.fill(y, y_stride, uv, uv_stride, sx, sy, side, side, 235);
                if self.noise != Noise::None && w >= NOISE_W && h >= NOISE_H {
                    let (x0, y0) = (w - NOISE_W, h - NOISE_H);
                    let mut block_row = [0u8; NOISE_W];
                    for row in y0..h {
                        let line = y.add(row * y_stride + x0);
                        if self.noise == Noise::Blocks && (row - y0) % 4 != 0 {
                            std::ptr::copy_nonoverlapping(block_row.as_ptr(), line, NOISE_W);
                            continue;
                        }
                        for i in 0..NOISE_W / 8 {
                            // xorshift64 : bruit pseudo-aléatoire rapide.
                            self.rng ^= self.rng << 13;
                            self.rng ^= self.rng >> 7;
                            self.rng ^= self.rng << 17;
                            let bytes = self.rng.to_le_bytes();
                            match self.noise {
                                Noise::Blocks => {
                                    for j in 0..8 {
                                        block_row[i * 8 + j] = bytes[j / 4];
                                    }
                                }
                                _ => block_row[i * 8..i * 8 + 8].copy_from_slice(&bytes),
                            }
                        }
                        std::ptr::copy_nonoverlapping(block_row.as_ptr(), line, NOISE_W);
                    }
                }
                // Code-barres : un carré blanc (1) ou noir (0) par bit, sur
                // une bande noire.
                self.fill(
                    y,
                    y_stride,
                    uv,
                    uv_stride,
                    0,
                    0,
                    BAR * (BARCODE_BITS + 2),
                    BAR * 2,
                    16,
                );
                for bit in 0..BARCODE_BITS {
                    let on = (index >> bit) & 1 == 1;
                    let x = BAR + bit * BAR;
                    self.fill(
                        y,
                        y_stride,
                        uv,
                        uv_stride,
                        x,
                        BAR / 2,
                        BAR,
                        BAR,
                        if on { 235 } else { 16 },
                    );
                }
            }
        }

        /// Rectangle de luma `luma`, chroma neutre.
        ///
        /// # Safety
        ///
        /// Mêmes conditions que `render`.
        #[allow(clippy::too_many_arguments)]
        unsafe fn fill(
            &self,
            y: *mut u8,
            y_stride: usize,
            uv: *mut u8,
            uv_stride: usize,
            x: usize,
            top: usize,
            w: usize,
            h: usize,
            luma: u8,
        ) {
            let x_end = (x + w).min(self.width);
            let y_end = (top + h).min(self.height);
            // SAFETY: rectangle borné à l'image.
            unsafe {
                for row in top..y_end {
                    std::ptr::write_bytes(y.add(row * y_stride + x), luma, x_end - x);
                }
                for row in top / 2..y_end / 2 {
                    std::ptr::write_bytes(uv.add(row * uv_stride + x), 128, x_end - x);
                }
            }
        }
    }

    /// Relit le numéro incrusté dans une image décodée ; `None` si le
    /// tampon n'est pas lisible.
    fn read_barcode(image: &CVPixelBuffer) -> Option<u64> {
        // SAFETY: verrou en lecture, relâché avant de rendre ; lectures
        // bornées par la taille du plan 0.
        unsafe {
            if CVPixelBufferLockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly) != 0 {
                return None;
            }
            let base = CVPixelBufferGetBaseAddressOfPlane(image, 0).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRowOfPlane(image, 0);
            let width = CVPixelBufferGetWidth(image);
            let height = CVPixelBufferGetHeight(image);
            let mut value = None;
            if !base.is_null() && width >= BAR * (BARCODE_BITS + 2) && height >= BAR * 2 {
                let mut v = 0u64;
                for bit in 0..BARCODE_BITS {
                    let x = BAR + bit * BAR + BAR / 2;
                    let y = BAR;
                    if *base.add(y * stride + x) > 128 {
                        v |= 1 << bit;
                    }
                }
                value = Some(v);
            }
            CVPixelBufferUnlockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly);
            value
        }
    }

    // -----------------------------------------------------------------------
    // Compteurs
    // -----------------------------------------------------------------------

    #[derive(Default)]
    struct Counters {
        generated: AtomicU64,
        producer_late: AtomicU64,
        encode_errors: AtomicU64,
        encoded: AtomicU64,
        encoder_dropped: AtomicU64,
        keyframes: AtomicU64,
        bytes: AtomicU64,
        dts_differs: AtomicU64,
        decode_submit_errors: AtomicU64,
        decoded: AtomicU64,
        decoded_verified: AtomicU64,
        decoded_wrong: AtomicU64,
        decoded_unreadable: AtomicU64,
        decode_failed: AtomicU64,
        decoded_out_of_order: AtomicU64,
        last_decoded: AtomicU64,
        generation_cpu_us: AtomicU64,
        thread_cpu_failed: AtomicBool,
        slices: Mutex<SliceCounts>,
    }

    /// Instants (horloge de l'hôte, ns) par image : 0 = pas encore vu.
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
        /// Le fil principal a pris ses relevés de départ.
        go: AtomicBool,
    }

    // -----------------------------------------------------------------------
    // Fils
    // -----------------------------------------------------------------------

    fn on_encoded(
        shared: &Shared,
        tx: &Mutex<Option<mpsc::Sender<EncodedFrame>>>,
        event: EncodeEvent,
    ) {
        let c = &shared.counters;
        match event {
            EncodeEvent::Dropped { id, status } => {
                c.encoder_dropped.fetch_add(1, Ordering::Relaxed);
                eprintln!("image {id} perdue par l'encodeur (statut {status})");
            }
            EncodeEvent::Frame(frame) => {
                c.encoded.fetch_add(1, Ordering::Relaxed);
                c.bytes
                    .fetch_add(frame.data.len() as u64, Ordering::Relaxed);
                if frame.keyframe {
                    c.keyframes.fetch_add(1, Ordering::Relaxed);
                }
                if frame.dts_differs {
                    c.dts_differs.fetch_add(1, Ordering::Relaxed);
                }
                if let Ok(mut slices) = c.slices.lock() {
                    slices.add(&frame.slices);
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

    fn on_decoded(shared: &Shared, event: DecodeEvent) {
        let c = &shared.counters;
        let Some(image) = event.image else {
            c.decode_failed.fetch_add(1, Ordering::Relaxed);
            eprintln!("image {} non décodée (statut {})", event.id, event.status);
            return;
        };
        c.decoded.fetch_add(1, Ordering::Relaxed);
        let previous = c.last_decoded.swap(event.id, Ordering::Relaxed);
        if event.id != 0 && event.id <= previous {
            c.decoded_out_of_order.fetch_add(1, Ordering::Relaxed);
        }
        match read_barcode(&image.0) {
            Some(read) if read == event.id & ((1 << BARCODE_BITS) - 1) => {
                c.decoded_verified.fetch_add(1, Ordering::Relaxed);
                Timeline::set(&shared.timeline.decoded, event.id, event.decoded_ns);
            }
            Some(read) => {
                c.decoded_wrong.fetch_add(1, Ordering::Relaxed);
                eprintln!("image {} décodée porte le numéro {read}", event.id);
            }
            None => {
                c.decoded_unreadable.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn producer(
        args: &Args,
        bitrate_bps: u32,
        shared: Arc<Shared>,
        tx: Arc<Mutex<Option<mpsc::Sender<EncodedFrame>>>>,
        ready: mpsc::SyncSender<anyhow::Result<Option<bool>>>,
    ) {
        let config = vt::EncoderConfig {
            width: args.width as i32,
            height: args.height as i32,
            fps: args.fps,
            bitrate_bps,
            low_latency: args.rate_control == RateControl::LowLatency,
        };
        let sink_shared = shared.clone();
        let encoder = match Encoder::new(
            config,
            Box::new(move |event| on_encoded(&sink_shared, &tx, event)),
        ) {
            Ok(encoder) => encoder,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        let Some(pool) = encoder.pixel_buffer_pool() else {
            let _ = ready.send(Err(anyhow::anyhow!(
                "pas de pool de tampons dans l'encodeur"
            )));
            return;
        };
        let _ = ready.send(Ok(encoder.hardware));
        while !shared.go.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut pattern = Pattern::new(args.width as usize, args.height as usize, args.noise);
        let period = Duration::from_secs_f64(1.0 / f64::from(args.fps));
        let c = &shared.counters;
        let mut next = Instant::now();
        let mut index = 0u64;
        while !shared.stop.load(Ordering::Relaxed) {
            let before = measure::thread_cpu_time();
            let buffer = match draw(&pool, &mut pattern, index) {
                Ok(buffer) => buffer,
                Err(error) => {
                    eprintln!("image {index} : {error:#}");
                    break;
                }
            };
            match before.zip(measure::thread_cpu_time()) {
                Some((a, b)) => {
                    c.generation_cpu_us
                        .fetch_add(b.saturating_sub(a).as_micros() as u64, Ordering::Relaxed);
                }
                None => c.thread_cpu_failed.store(true, Ordering::Relaxed),
            }
            Timeline::set(&shared.timeline.submit, index, host_ns());
            let pts = vt::CMTime_make(index as i64, args.fps as i32);
            if let Err(error) = encoder.encode(&buffer, pts, index, index == 0) {
                c.encode_errors.fetch_add(1, Ordering::Relaxed);
                eprintln!("image {index} : {error:#}");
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
        encoder.flush();
        drop(encoder);
    }

    fn draw(
        pool: &CVPixelBufferPool,
        pattern: &mut Pattern,
        index: u64,
    ) -> anyhow::Result<CFRetained<CVPixelBuffer>> {
        let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
        // SAFETY: pool valide ; `out` reçoit un tampon retenu (+1).
        let status = unsafe {
            CVPixelBufferPool::create_pixel_buffer(None, pool, std::ptr::NonNull::from(&mut out))
        };
        let ptr = std::ptr::NonNull::new(out)
            .filter(|_| status == 0)
            .ok_or_else(|| anyhow::anyhow!("CVPixelBufferPoolCreatePixelBuffer : {status}"))?;
        // SAFETY: tampon rendu retenu par une fonction « Create ».
        let buffer = unsafe { CFRetained::from_raw(ptr) };
        // SAFETY: tampon verrouillé pendant l'écriture ; les plans ont la
        // taille demandée au pool (largeur × hauteur NV12).
        unsafe {
            anyhow::ensure!(
                CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) == 0,
                "verrou du tampon"
            );
            pattern.render(
                index,
                CVPixelBufferGetBaseAddressOfPlane(&buffer, 0).cast(),
                CVPixelBufferGetBytesPerRowOfPlane(&buffer, 0),
                CVPixelBufferGetBaseAddressOfPlane(&buffer, 1).cast(),
                CVPixelBufferGetBytesPerRowOfPlane(&buffer, 1),
            );
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
        }
        Ok(buffer)
    }

    // -----------------------------------------------------------------------
    // Mesure
    // -----------------------------------------------------------------------

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        anyhow::ensure!(args.fps == 30 || args.fps == 60, "--fps : 30 ou 60");
        // La mire (code-barres, pavé) suppose au moins 1280 × 720, en pair.
        anyhow::ensure!(
            args.width >= 1280 && args.height >= 720 && args.width % 2 == 0 && args.height % 2 == 0,
            "--width ≥ 1280 et --height ≥ 720, pairs"
        );
        let bitrate_bps = args
            .bitrate_kbps
            .unwrap_or(if args.fps == 60 { 6000 } else { 4000 })
            * 1000;
        let capacity = (args.duration as usize + 10) * args.fps as usize;
        let shared = Arc::new(Shared {
            counters: Counters::default(),
            timeline: Timeline::new(capacity),
            stop: AtomicBool::new(false),
            go: AtomicBool::new(false),
        });
        let scale = measure::rusage_scale();

        // Décodeur : son propre fil, alimenté par les octets encodés.
        let (tx, rx) = mpsc::channel::<EncodedFrame>();
        let tx = Arc::new(Mutex::new(Some(tx)));
        let (dec_ready_tx, dec_ready_rx) = mpsc::sync_channel::<(Option<bool>, u32)>(1);
        let decoder_thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("décodeur".into())
                .spawn(move || {
                    let sink_shared = shared.clone();
                    let mut decoder =
                        Decoder::new(Box::new(move |event| on_decoded(&sink_shared, event)));
                    while let Ok(frame) = rx.recv() {
                        if let Err(error) = decoder.decode(&frame) {
                            shared
                                .counters
                                .decode_submit_errors
                                .fetch_add(1, Ordering::Relaxed);
                            eprintln!("{error:#}");
                        }
                    }
                    decoder.flush();
                    let _ = dec_ready_tx.send((decoder.hardware, decoder.sessions_created));
                })?
        };

        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let producer_thread = {
            let args = args.clone();
            let shared = shared.clone();
            let tx = tx.clone();
            std::thread::Builder::new()
                .name("producteur".into())
                .spawn(move || producer(&args, bitrate_bps, shared, tx, ready_tx))?
        };
        let encoder_hw = ready_rx
            .recv()
            .map_err(|_| anyhow::anyhow!("le producteur s'est arrêté au démarrage"))??;
        // Début de la mesure : encodeur prêt (sa création n'est pas comptée).
        let helpers_before = HelperSnapshot::take();
        let cpu_start = measure::process_cpu_time();
        let started = Instant::now();
        shared.go.store(true, Ordering::Release);

        // Progression toutes les 30 s.
        let deadline = started + Duration::from_secs(args.duration);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_secs(1).min(deadline - Instant::now()));
            let s = started.elapsed().as_secs();
            if s > 0 && s.is_multiple_of(30) {
                let c = &shared.counters;
                eprintln!(
                    "{s} s : générées {}, encodées {}, décodées {}",
                    c.generated.load(Ordering::Relaxed),
                    c.encoded.load(Ordering::Relaxed),
                    c.decoded_verified.load(Ordering::Relaxed)
                );
            }
        }
        // Relevés de fin avant l'arrêt : les services VideoToolbox peuvent
        // disparaître dès la libération des sessions.
        let elapsed = started.elapsed().as_secs_f64();
        let cpu_end = measure::process_cpu_time();
        let helpers_after = HelperSnapshot::take();
        shared.stop.store(true, Ordering::Relaxed);
        let _ = producer_thread.join();
        // L'encodeur a tout rendu : on ferme le canal, le décodeur termine.
        if let Ok(mut guard) = tx.lock() {
            guard.take();
        }
        let _ = decoder_thread.join();
        let (decoder_hw, decoder_sessions) = dec_ready_rx.recv().unwrap_or((None, 0));

        report(
            &args,
            bitrate_bps,
            &shared,
            elapsed,
            cpu_start
                .zip(cpu_end)
                .map(|(a, b)| b.saturating_sub(a).as_secs_f64()),
            scale.map(|s| measure::helper_cpu(&helpers_before, &helpers_after, s)),
            encoder_hw,
            decoder_hw,
            decoder_sessions,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn report(
        args: &Args,
        bitrate_bps: u32,
        shared: &Shared,
        elapsed: f64,
        cpu: Option<f64>,
        helpers: Option<measure::HelperCpu>,
        encoder_hw: Option<bool>,
        decoder_hw: Option<bool>,
        decoder_sessions: u32,
    ) {
        let c = &shared.counters;
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let generated = load(&c.generated);
        let encoded = load(&c.encoded);
        let verified = load(&c.decoded_verified);
        let slices = c.slices.lock().map(|s| *s).unwrap_or_default();
        let lost = generated.saturating_sub(verified);

        // Délais par image (ms).
        let t = &shared.timeline;
        let mut encode_ms = Vec::new();
        let mut decode_ms = Vec::new();
        let mut total_ms = Vec::new();
        for id in 0..(generated as usize).min(t.submit.len()) {
            let s = t.submit[id].load(Ordering::Relaxed);
            let e = t.encoded[id].load(Ordering::Relaxed);
            let d = t.decoded[id].load(Ordering::Relaxed);
            if s > 0 && e > 0 {
                encode_ms.push((e.saturating_sub(s)) as f64 / 1e6);
            }
            if e > 0 && d > 0 {
                decode_ms.push((d.saturating_sub(e)) as f64 / 1e6);
            }
            if s > 0 && d > 0 {
                total_ms.push((d.saturating_sub(s)) as f64 / 1e6);
            }
        }
        let encode = Stats::of(&encode_ms);
        let decode = Stats::of(&decode_ms);
        let total = Stats::of(&total_ms);

        let generation = (!c.thread_cpu_failed.load(Ordering::Relaxed))
            .then(|| load(&c.generation_cpu_us) as f64 / 1e6);
        let pct = |secs: f64| secs / elapsed * 100.0;
        let cpu_pct = cpu.map(pct);
        let cpu_without_generation = cpu.zip(generation).map(|(a, g)| pct(a - g));
        let (helper_text, helper_json, helper_total_pct) = match &helpers {
            Some((list, unreadable)) => {
                let helper_total_pct = Some(pct(list.iter().map(|(_, s)| s).sum::<f64>()));
                let helper_text = format!(
                    "{} ; non mesurés (autre utilisateur ou absents) : {}",
                    list.iter()
                        .map(|(n, s)| format!("{n} {:.2} %", pct(*s)))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if unreadable.is_empty() {
                        "aucun".into()
                    } else {
                        unreadable.join(", ")
                    }
                );
                let helper_json = format!(
                    "{{{}}}",
                    list.iter()
                        .map(|(n, s)| format!("{}:{:.3}", measure::json_str(n), pct(*s)))
                        .collect::<Vec<_>>()
                        .join(",")
                );
                (helper_text, helper_json, helper_total_pct)
            }
            None => (
                "non mesuré (étalonnage de proc_pid_rusage impossible)".to_string(),
                "null".to_string(),
                None,
            ),
        };
        let fps_real = verified as f64 / elapsed;
        // Images attendues au rythme demandé : les échéances manquées par le
        // générateur sont des images qui n'existent pas.
        let expected = (elapsed * f64::from(args.fps)).round() as u64;
        let total_pct = cpu_without_generation
            .zip(helper_total_pct)
            .map(|(a, b)| a + b);
        let kbps = load(&c.bytes) as f64 * 8.0 / elapsed / 1000.0;
        let rate = format!("{:?}", args.rate_control).to_lowercase();
        let machine = measure::machine();
        let bool_text = |b: Option<bool>| b.map_or("non mesuré".to_string(), |b| b.to_string());

        println!();
        println!(
            "=== T20 macos_codec : {}x{}, {} i/s, {} kbit/s visés, régulation {rate}, pavé {:?} ===",
            args.width,
            args.height,
            args.fps,
            bitrate_bps / 1000,
            args.noise
        );
        println!("machine : {machine} (critère de processeur prévu pour un M1)");
        println!("durée {elapsed:.1} s (demandée {} s)", args.duration);
        println!(
            "encodeur matériel : {} (exigé à la création : RequireHardwareAcceleratedVideoEncoder) ; décodeur matériel : {} ; sessions de décodage ouvertes : {decoder_sessions}",
            encoder_hw.map_or("propriété non lisible".to_string(), |b| b.to_string()),
            bool_text(decoder_hw)
        );
        println!(
            "images générées {generated}, encodées {encoded} (perdues par l'encodeur {}, erreurs d'envoi {}), décodées {} dont vérifiées {verified} (mauvais numéro {}, illisibles {}, échecs {}, erreurs d'envoi {}), hors ordre {}",
            load(&c.encoder_dropped),
            load(&c.encode_errors),
            load(&c.decoded),
            load(&c.decoded_wrong),
            load(&c.decoded_unreadable),
            load(&c.decode_failed),
            load(&c.decode_submit_errors),
            load(&c.decoded_out_of_order)
        );
        println!(
            "images perdues (générées − décodées vérifiées) : {lost} ; échéances manquées par le générateur : {}",
            load(&c.producer_late)
        );
        println!(
            "images attendues à {} i/s sur la durée : {expected} ; images par seconde décodées : {fps_real:.2}",
            args.fps
        );
        println!(
            "tranches : I {}, P {}, B {}, autres {}, illisibles {} ; DTS ≠ PTS : {} ; images clés {}",
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            slices.unparsed,
            load(&c.dts_differs),
            load(&c.keyframes)
        );
        println!("débit réel : {kbps:.0} kbit/s");
        println!("délai encodage (envoi → image encodée) : {}", encode.text());
        println!(
            "délai décodage (image encodée → image décodée) : {}",
            decode.text()
        );
        println!("délai encodage + décodage : {}", total.text());
        println!(
            "processeur du processus : {} % d'un cœur ; hors génération de la mire {} %",
            text_opt(cpu_pct, ""),
            text_opt(cpu_without_generation, "")
        );
        println!("services du système pendant la mesure : {helper_text}");
        println!(
            "total processus hors mire + services lisibles : {} % d'un cœur",
            text_opt(total_pct, "")
        );

        let json = format!(
            concat!(
                "{{\"test\":\"codec\",\"machine\":{},\"width\":{},\"height\":{},\"fps_target\":{},",
                "\"bitrate_target_kbps\":{},\"rate_control\":\"{}\",\"noise\":\"{}\",\"duration_s\":{:.1},",
                "\"encoder_hw\":{},\"decoder_hw\":{},\"decoder_sessions\":{},",
                "\"generated\":{},\"encoded\":{},\"encoder_dropped\":{},\"encode_errors\":{},",
                "\"decoded\":{},\"decoded_verified\":{},\"decoded_wrong\":{},\"decoded_unreadable\":{},",
                "\"decode_failed\":{},\"decode_submit_errors\":{},\"decoded_out_of_order\":{},",
                "\"lost\":{},\"producer_late\":{},\"fps_decoded\":{:.2},",
                "\"slices\":{{\"i\":{},\"p\":{},\"b\":{},\"other\":{},\"unparsed\":{}}},",
                "\"dts_differs\":{},\"keyframes\":{},\"kbps_real\":{:.0},",
                "\"encode_latency\":{},\"decode_latency\":{},\"total_latency\":{},",
                "\"cpu_pct_one_core\":{},\"cpu_pct_without_generation\":{},",
                "\"helpers_cpu_pct\":{},\"helpers_total_pct\":{},\"total_cpu_pct\":{},\"expected\":{}}}"
            ),
            measure::json_str(&machine),
            args.width,
            args.height,
            args.fps,
            bitrate_bps / 1000,
            rate,
            format!("{:?}", args.noise).to_lowercase(),
            elapsed,
            encoder_hw.map_or("null".into(), |b| b.to_string()),
            decoder_hw.map_or("null".into(), |b| b.to_string()),
            decoder_sessions,
            generated,
            encoded,
            load(&c.encoder_dropped),
            load(&c.encode_errors),
            load(&c.decoded),
            verified,
            load(&c.decoded_wrong),
            load(&c.decoded_unreadable),
            load(&c.decode_failed),
            load(&c.decode_submit_errors),
            load(&c.decoded_out_of_order),
            lost,
            load(&c.producer_late),
            fps_real,
            slices.i,
            slices.p,
            slices.b,
            slices.other,
            slices.unparsed,
            load(&c.dts_differs),
            load(&c.keyframes),
            kbps,
            encode.json(),
            decode.json(),
            total.json(),
            json_opt(cpu_pct),
            json_opt(cpu_without_generation),
            helper_json,
            json_opt(helper_total_pct),
            json_opt(total_pct),
            expected,
        );
        measure::emit_json("T20", &json, args.out.as_deref());
    }
}
