//! Prototype T22 (jetable) : DeepFilterNet 3 par libDF, mesuré hors de tout
//! rappel audio, sur des blocs de 480 échantillons (10 ms à 48 kHz).
//!
//! Mesures : temps par bloc sur 60 s de voix synthétique bruitée, latence
//! ajoutée (rapportée par libDF et retrouvée par corrélation), 5 min de
//! silence numérique (échantillons invalides, temps par bloc), 5 min de
//! quasi-silence à -60 dBFS, baisse de bruit sur des bruits générés. Imprime un récapitulatif puis une ligne
//! `T22_JSON {...}` ; `--out <fichier>` ajoute cette ligne au fichier.
//!
//! ```text
//! cargo run --release -p disvoice-client-core --features deepfilter --example deepfilter_bench
//! ```
//!
//! Sans la feature `deepfilter`, l'exemple compile quand même (il sert de
//! binaire de référence pour mesurer le poids de libDF) et dit qu'il ne
//! mesure rien.

#[cfg(feature = "deepfilter")]
mod bench {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::Instant;

    use anyhow::{Context, Result, anyhow};
    use df::tract::{DfParams, DfTract, RuntimeParams};
    use serde_json::{Value, json};
    use tract_onnx::prelude::tract_ndarray::Array2;

    const RATE: usize = 48_000;
    const BLOCK: usize = 480;
    const SECOND: usize = RATE;
    /// Valeur efficace des bruits de la mesure de baisse de bruit (-26 dBFS).
    const NOISE_RMS: f32 = 0.05;

    /// Options de la ligne de commande.
    struct Options {
        out: Option<PathBuf>,
    }

    fn parse_args() -> Result<Option<Options>> {
        let mut out = None;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--help" | "-h" => return Ok(None),
                "--out" => out = Some(PathBuf::from(args.next().context("--out sans fichier")?)),
                other => return Err(anyhow!("option inconnue : {other} (voir --help)")),
            }
        }
        Ok(Some(Options { out }))
    }

    const HELP: &str = "deepfilter_bench : mesures du prototype T22 (DeepFilterNet 3)\n\
        \n\
        Usage : deepfilter_bench [--out <fichier>]\n\
        \n\
        --out <fichier>  ajoute la ligne T22_JSON à la fin du fichier\n\
        --help           cette aide\n\
        \n\
        Durée : quelques minutes (environ 12 min de signal traité). Lancer en --release, machine au repos.";

    /// Générateur pseudo-aléatoire déterministe (xorshift64*).
    struct Rng(u64);

    impl Rng {
        fn uniform(&mut self) -> f32 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
            bits as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        }
    }

    /// Bruit blanc uniforme de valeur efficace `rms`.
    fn white_noise(rms: f32, len: usize, seed: u64) -> Vec<f32> {
        let mut rng = Rng(seed);
        let scale = rms * 3f32.sqrt();
        (0..len).map(|_| rng.uniform() * scale).collect()
    }

    /// Bruit grave (« ventilateur ») : bruit blanc passé dans un passe-bas
    /// du premier ordre, ramené à la valeur efficace `rms`.
    fn low_noise(rms_target: f32, len: usize, seed: u64) -> Vec<f32> {
        let mut state = 0.0f32;
        let mut out: Vec<f32> = white_noise(1.0, len, seed)
            .into_iter()
            .map(|x| {
                state += 0.05 * (x - state);
                state
            })
            .collect();
        let gain = rms_target / rms(&out);
        out.iter_mut().for_each(|x| *x *= gain);
        out
    }

    /// Voix synthétique : harmoniques d'une fondamentale qui glisse entre
    /// 100 et 220 Hz, pondérées par deux formants qui bougent, découpées en
    /// syllabes (enveloppe à environ 4 Hz) avec des pauses.
    fn synthetic_voice(len: usize, seed: u64) -> Vec<f32> {
        let mut rng = Rng(seed);
        let mut phase = 0.0f32;
        let mut out = Vec::with_capacity(len);
        for n in 0..len {
            let t = n as f32 / RATE as f32;
            let f0 = 160.0 + 60.0 * (t * 0.7).sin() + 10.0 * (t * 5.0).sin();
            phase = (phase + f0 / RATE as f32).fract();
            let f1 = 600.0 + 250.0 * (t * 3.1).sin();
            let f2 = 1700.0 + 500.0 * (t * 2.3).cos();
            let mut sample = 0.0;
            for k in 1..=30 {
                let fk = f0 * k as f32;
                let weight = formant(fk, f1, 120.0) + 0.5 * formant(fk, f2, 200.0);
                sample += weight * (std::f32::consts::TAU * phase * k as f32).sin();
            }
            let syllable = (t * 4.0 * std::f32::consts::PI).sin().max(0.0);
            let pause = if (t * 0.5).fract() < 0.8 { 1.0 } else { 0.0 };
            out.push(0.03 * sample * syllable * pause + 0.002 * rng.uniform());
        }
        out
    }

    fn formant(f: f32, center: f32, width: f32) -> f32 {
        let d = (f - center) / width;
        1.0 / (1.0 + d * d)
    }

    fn rms(samples: &[f32]) -> f32 {
        let energy: f64 = samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        (energy / samples.len().max(1) as f64).sqrt() as f32
    }

    /// Résultat d'un passage dans DeepFilterNet.
    struct Pass {
        output: Vec<f32>,
        /// Temps de traitement de chaque bloc, en microsecondes.
        times_us: Vec<f64>,
        invalid: usize,
    }

    /// Traite `input` par blocs de 480 échantillons, en chronométrant chaque
    /// appel à libDF. Les tampons sont alloués une fois, avant la boucle.
    fn run(df: &mut DfTract, input: &[f32]) -> Result<Pass> {
        let mut noisy = Array2::<f32>::zeros((1, BLOCK));
        let mut enhanced = Array2::<f32>::zeros((1, BLOCK));
        let mut output = Vec::with_capacity(input.len());
        let mut times_us = Vec::with_capacity(input.len() / BLOCK);
        let mut invalid = 0;
        for chunk in input.as_chunks::<BLOCK>().0 {
            noisy.iter_mut().zip(chunk).for_each(|(d, s)| *d = *s);
            let start = Instant::now();
            df.process(noisy.view(), enhanced.view_mut())
                .map_err(|e| anyhow!("libDF : {e}"))?;
            times_us.push(start.elapsed().as_secs_f64() * 1e6);
            invalid += enhanced.iter().filter(|x| !x.is_finite()).count();
            output.extend(enhanced.iter());
        }
        Ok(Pass {
            output,
            times_us,
            invalid,
        })
    }

    /// Médiane, p95, p99 et maximum, en millisecondes.
    fn stats(times_us: &[f64]) -> Value {
        if times_us.is_empty() {
            return json!({ "blocks": 0 });
        }
        let mut sorted = times_us.to_vec();
        sorted.sort_by(f64::total_cmp);
        let pick = |p: f64| {
            let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
            sorted[rank - 1] / 1000.0
        };
        let mean = sorted.iter().sum::<f64>() / sorted.len() as f64 / 1000.0;
        json!({
            "blocks": sorted.len(),
            "median_ms": round3(pick(0.5)),
            "p95_ms": round3(pick(0.95)),
            "p99_ms": round3(pick(0.99)),
            "max_ms": round3(pick(1.0)),
            "mean_ms": round3(mean),
        })
    }

    fn round3(x: f64) -> f64 {
        (x * 1000.0).round() / 1000.0
    }

    /// Décalage (en échantillons) qui maximise la corrélation normalisée
    /// entre l'entrée et la sortie, cherché entre 0 et `max_lag`.
    fn best_lag(input: &[f32], output: &[f32], max_lag: usize) -> (usize, f64) {
        let len = input.len().min(output.len()).saturating_sub(max_lag);
        let mut best = (0, f64::MIN);
        for lag in 0..=max_lag {
            let (mut xy, mut xx, mut yy) = (0f64, 0f64, 0f64);
            for n in 0..len {
                let x = f64::from(input[n]);
                let y = f64::from(output[n + lag]);
                xy += x * y;
                xx += x * x;
                yy += y * y;
            }
            let r = xy / (xx * yy).sqrt().max(f64::MIN_POSITIVE);
            if r > best.1 {
                best = (lag, r);
            }
        }
        best
    }

    /// Baisse de bruit en dB après une seconde de mise en route.
    fn reduction_db(df: &mut DfTract, noise: &[f32]) -> Result<(f64, usize)> {
        let pass = run(df, noise)?;
        let before = rms(&noise[SECOND..]);
        let after = rms(&pass.output[SECOND..]).max(1e-12);
        Ok((
            round3(20.0 * f64::from(before / after).log10()),
            pass.invalid,
        ))
    }

    fn new_model() -> Result<(DfTract, f64)> {
        let start = Instant::now();
        // Modèle DeepFilterNet 3 embarqué (feature `default-model` de libDF),
        // paramètres d'exécution par défaut (un canal, sans post-filtre).
        let df = DfTract::new(DfParams::default(), &RuntimeParams::default())
            .map_err(|e| anyhow!("chargement du modèle : {e}"))?;
        Ok((df, start.elapsed().as_secs_f64() * 1000.0))
    }

    fn cpu_name() -> String {
        if let Ok(name) = std::env::var("PROCESSOR_IDENTIFIER") {
            return name;
        }
        std::process::Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|| "inconnu".to_owned())
    }

    /// Passe principale : 60 s de voix synthétique + bruit blanc (RSB 10 dB).
    fn timing_pass(df: &mut DfTract) -> Result<(Value, usize, Vec<f32>, Vec<f32>)> {
        let voice = synthetic_voice(60 * SECOND, 1);
        let noise = white_noise(rms(&voice) / 10f32.powf(0.5), voice.len(), 2);
        let noisy: Vec<f32> = voice.iter().zip(&noise).map(|(v, n)| v + n).collect();
        let pass = run(df, &noisy)?;
        Ok((stats(&pass.times_us), pass.invalid, noisy, pass.output))
    }

    /// 5 min de zéros, puis 10 s de voix bruitée pour vérifier que l'état
    /// du réseau reste sain après le silence. L'encodeur tourne sur chaque
    /// bloc de zéros : le saut « RMS trop faible » de libDF ne se déclenche
    /// pas, car l'application d'un masque nul remet son compteur à zéro.
    fn silence_pass(df: &mut DfTract) -> Result<(Value, usize)> {
        let zeros = vec![0.0f32; 300 * SECOND];
        let silent = run(df, &zeros)?;
        let voice = synthetic_voice(10 * SECOND, 3);
        let noise = white_noise(0.01, voice.len(), 4);
        let after: Vec<f32> = voice.iter().zip(&noise).map(|(v, n)| v + n).collect();
        let resumed = run(df, &after)?;
        let report = json!({
            "seconds": 300,
            "invalid_samples": silent.invalid,
            "max_abs_output": silent.output.iter().fold(0f32, |m, x| m.max(x.abs())),
            "timing": stats(&silent.times_us),
            "after_silence_invalid_samples": resumed.invalid,
            "after_silence_timing": stats(&resumed.times_us),
        });
        Ok((report, silent.invalid + resumed.invalid))
    }

    /// 5 min de quasi-silence (bruit blanc à -60 dBFS) : le modèle tourne
    /// sur des valeurs minuscules (dénormalisés éventuels).
    fn quiet_pass(df: &mut DfTract) -> Result<(Value, usize)> {
        let quiet = white_noise(1e-3, 300 * SECOND, 5);
        let pass = run(df, &quiet)?;
        let report = json!({
            "seconds": 300,
            "level_dbfs": -60,
            "invalid_samples": pass.invalid,
            "timing": stats(&pass.times_us),
        });
        Ok((report, pass.invalid))
    }

    fn print_summary(report: &Value) {
        let timing = &report["timing_60s_voice_noise"];
        let silence = &report["silence_5min"];
        let quiet = &report["quiet_5min_-60dBFS"];
        let latency = &report["latency"];
        let noise = &report["noise_reduction_db"];
        println!("== T22 : DeepFilterNet 3 (libDF), blocs de 480 échantillons ==");
        println!("machine : {} / {}", report["os"], report["cpu"]);
        println!("chargement du modèle : {} ms", report["model_load_ms"]);
        println!(
            "60 s voix+bruit : médiane {} ms, p95 {} ms, p99 {} ms, max {} ms ({} blocs)",
            timing["median_ms"],
            timing["p95_ms"],
            timing["p99_ms"],
            timing["max_ms"],
            timing["blocks"]
        );
        println!(
            "latence : libDF {} ms ; corrélation {} ms (r = {})",
            latency["reported_ms"], latency["measured_ms"], latency["correlation"]
        );
        println!(
            "5 min de zéros : {} échantillons invalides, médiane {} ms, p99 {} ms, max {} ms ; \
             après : {} invalides",
            silence["invalid_samples"],
            silence["timing"]["median_ms"],
            silence["timing"]["p99_ms"],
            silence["timing"]["max_ms"],
            silence["after_silence_invalid_samples"]
        );
        println!(
            "5 min à -60 dBFS : {} invalides, médiane {} ms, p99 {} ms, max {} ms",
            quiet["invalid_samples"],
            quiet["timing"]["median_ms"],
            quiet["timing"]["p99_ms"],
            quiet["timing"]["max_ms"]
        );
        println!(
            "baisse de bruit : blanc {} dB, grave {} dB",
            noise["white"], noise["low"]
        );
        println!(
            "échantillons invalides au total : {}",
            report["invalid_samples_total"]
        );
    }

    /// Lance toutes les passes et assemble le rapport JSON.
    fn measure() -> Result<Value> {
        let (mut df, load_ms) = new_model()?;
        // Même formule que le binaire `deep-filter` de libDF pour compenser
        // le retard : STFT (fft - hop) + anticipation du modèle.
        let reported = (df.fft_size - df.hop_size + df.lookahead * df.hop_size) as f64;
        let (timing, timing_invalid, noisy, enhanced) = timing_pass(&mut df)?;
        let (lag, r) = best_lag(&noisy, &enhanced, 4800);
        let (silence, silence_invalid) = silence_pass(&mut df)?;
        let (quiet, quiet_invalid) = quiet_pass(&mut df)?;
        let white = white_noise(NOISE_RMS, 20 * SECOND, 6);
        let (white_db, white_invalid) = reduction_db(&mut df, &white)?;
        let low = low_noise(NOISE_RMS, 20 * SECOND, 7);
        let (low_db, low_invalid) = reduction_db(&mut df, &low)?;
        let invalid_total =
            timing_invalid + silence_invalid + quiet_invalid + white_invalid + low_invalid;
        Ok(json!({
            "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            "cpu": cpu_name(),
            "block_samples": BLOCK,
            "model_load_ms": round3(load_ms),
            "timing_60s_voice_noise": timing,
            "latency": {
                "fft_size": df.fft_size,
                "hop_size": df.hop_size,
                "lookahead_frames": df.lookahead,
                "reported_samples": reported,
                "reported_ms": round3(reported * 1000.0 / RATE as f64),
                "measured_samples": lag,
                "measured_ms": round3(lag as f64 * 1000.0 / RATE as f64),
                "correlation": round3(r),
            },
            "silence_5min": silence,
            "quiet_5min_-60dBFS": quiet,
            "noise_reduction_db": { "white": white_db, "low": low_db, "input_rms": NOISE_RMS },
            "invalid_samples_total": invalid_total,
        }))
    }

    /// Point d'entrée de l'exemple avec la feature `deepfilter`.
    pub(super) fn main() -> Result<()> {
        let Some(options) = parse_args()? else {
            println!("{HELP}");
            return Ok(());
        };
        let report = measure()?;
        print_summary(&report);
        let line = format!("T22_JSON {report}");
        println!("{line}");
        if let Some(path) = options.out {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .with_context(|| format!("ouverture de {}", path.display()))?;
            writeln!(file, "{line}")?;
        }
        Ok(())
    }
}

#[cfg(feature = "deepfilter")]
fn main() -> anyhow::Result<()> {
    bench::main()
}

#[cfg(not(feature = "deepfilter"))]
fn main() {
    // Binaire de référence pour la taille : rien à mesurer sans libDF.
    eprintln!("deepfilter_bench : compilé sans la feature `deepfilter`, rien à mesurer.");
    std::process::exit(2);
}
