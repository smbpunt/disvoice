//! Banc de mesure de la réduction de bruit « Avancée » (T33) : le réducteur
//! du client ([`DeepFilter`]), mesuré hors de tout rappel audio, sur des
//! blocs de 480 échantillons (10 ms à 48 kHz).
//!
//! Mesures : chargement du modèle et libération, temps par bloc sur 60 s de
//! voix synthétique bruitée, appel direct (critère : médiane < 2 ms, p99
//! < 4 ms), puis 30 s par le thread du réducteur ([`HostedDeepFilter`],
//! chemin du client : un bloc toutes les 10 ms, aller-retour mesuré),
//! latence annoncée et retrouvée par corrélation (≤ 40 ms), silence
//! numérique (aucun échantillon invalide), baisse d'un bruit blanc. Imprime
//! un récapitulatif puis une ligne `T33_JSON {...}` ; `--out <fichier>`
//! ajoute cette ligne au fichier.
//!
//! Binaire à part (et non exemple) : sa construction ne compile pas les
//! dépendances de test de la bibliothèque.
//!
//! ```text
//! cargo run --release -p disvoice-client-core --features deepfilter --bin deepfilter_bench
//! ```

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use disvoice_client_core::{DeepFilter, HostedDeepFilter};
use serde_json::{Value, json};

const RATE: usize = 48_000;
const BLOCK: usize = 480;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str =
    "deepfilter_bench : mesures de la réduction de bruit « Avancée » (DeepFilterNet 3)

Usage : deepfilter_bench [--silence-seconds <n>] [--out <fichier>]

  --silence-seconds <n>  durée du silence numérique, en secondes (300 par défaut)
  --out <fichier>        ajoute la ligne T33_JSON à la fin du fichier
  --help                 cette aide

Durée : 1,5 à 2,5 minutes avec les réglages par défaut. Machine au repos,
binaire compilé en --release.";

/// Durée de la série par le thread du réducteur, jouée en temps réel.
const HOSTED_SECONDS: usize = 30;

/// Options de la ligne de commande.
struct Options {
    silence_seconds: usize,
    out: Option<PathBuf>,
}

fn parse_args() -> Result<Option<Options>> {
    let mut options = Options {
        silence_seconds: 300,
        out: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--silence-seconds" => {
                options.silence_seconds =
                    args.next().ok_or("--silence-seconds sans durée")?.parse()?;
            }
            "--out" => options.out = Some(PathBuf::from(args.next().ok_or("--out sans fichier")?)),
            other => return Err(format!("option inconnue : {other} (voir --help)").into()),
        }
    }
    Ok(Some(options))
}

/// Générateur pseudo-aléatoire déterministe (xorshift64*), dans [-1, 1).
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

/// Voix synthétique : harmoniques d'une fondamentale qui glisse entre 100
/// et 220 Hz, deux formants qui bougent, syllabes d'environ 4 Hz et pauses.
fn synthetic_voice(len: usize) -> Vec<f32> {
    let mut phase = 0.0f32;
    (0..len)
        .map(|n| {
            let t = n as f32 / RATE as f32;
            let f0 = 160.0 + 60.0 * (t * 0.7).sin() + 10.0 * (t * 5.0).sin();
            phase = (phase + f0 / RATE as f32).fract();
            let f1 = 600.0 + 250.0 * (t * 3.1).sin();
            let f2 = 1700.0 + 500.0 * (t * 2.3).cos();
            let sample: f32 = (1..=30)
                .map(|k| {
                    let fk = f0 * k as f32;
                    let weight = formant(fk, f1, 120.0) + 0.5 * formant(fk, f2, 200.0);
                    weight * (std::f32::consts::TAU * phase * k as f32).sin()
                })
                .sum();
            let syllable = (t * 4.0 * std::f32::consts::PI).sin().max(0.0);
            let pause = if (t * 0.5).fract() < 0.8 { 1.0 } else { 0.0 };
            0.03 * sample * syllable * pause
        })
        .collect()
}

fn formant(f: f32, center: f32, width: f32) -> f32 {
    let d = (f - center) / width;
    1.0 / (1.0 + d * d)
}

/// Valeur efficace de sortie sous laquelle la sortie est tenue pour nulle
/// (-180 dBFS) : en dessous, un rapport d'entrée sur sortie mesure ce
/// plancher et non le réducteur.
const SILENT_OUTPUT_RMS: f32 = 1e-9;

/// Baisse d'un bruit, en dB ; `None` si la sortie est nulle, le rapport
/// n'ayant alors pas de sens.
fn white_noise_reduction_db(input_rms: f32, output_rms: f32) -> Option<f64> {
    (output_rms >= SILENT_OUTPUT_RMS).then(|| 20.0 * f64::from(input_rms / output_rms).log10())
}

/// Bruit blanc seul pendant 20 s : valeur efficace de sortie (hors première
/// seconde), baisse en dB et échantillons invalides.
fn white_noise_pass(filter: &mut DeepFilter) -> (f32, Option<f64>, usize) {
    let white = white_noise(0.05, 20 * RATE, 6);
    let reduced = run(filter, &white);
    let output_rms = rms(&reduced.output[RATE..]);
    let reduction_db = white_noise_reduction_db(rms(&white[RATE..]), output_rms);
    (output_rms, reduction_db, reduced.invalid)
}

fn rms(samples: &[f32]) -> f32 {
    let energy: f64 = samples.iter().map(|&x| f64::from(x).powi(2)).sum();
    (energy / samples.len().max(1) as f64).sqrt() as f32
}

/// Sortie d'un passage, temps de chaque bloc (µs) et échantillons invalides.
struct Pass {
    output: Vec<f32>,
    times_us: Vec<f64>,
    invalid: usize,
}

fn run(filter: &mut DeepFilter, input: &[f32]) -> Pass {
    let mut pass = Pass {
        output: Vec::with_capacity(input.len()),
        times_us: Vec::with_capacity(input.len() / BLOCK),
        invalid: 0,
    };
    for chunk in input.as_chunks::<BLOCK>().0 {
        let mut block = *chunk;
        let start = Instant::now();
        filter.process(&mut block);
        pass.times_us.push(start.elapsed().as_secs_f64() * 1e6);
        pass.invalid += block.iter().filter(|x| !x.is_finite()).count();
        pass.output.extend_from_slice(&block);
    }
    pass
}

/// Voix bruitée passée par le thread du réducteur, comme dans le client :
/// un bloc toutes les 10 ms, aller-retour mesuré. Un bloc sans réponse
/// dans le délai du client arrête la série (le client abandonnerait
/// « Avancée ») et est noté.
fn run_hosted(input: &[f32]) -> Result<Value> {
    let start = Instant::now();
    let mut hosted = HostedDeepFilter::start()?;
    let load_ms = ms_since(start);
    let mut times_us = Vec::with_capacity(input.len() / BLOCK);
    let mut abandoned = None;
    let mut next = Instant::now();
    for (index, chunk) in input.as_chunks::<BLOCK>().0.iter().enumerate() {
        next += Duration::from_millis(10);
        let mut block = *chunk;
        let start = Instant::now();
        if let Err(error) = hosted.process(&mut block) {
            abandoned = Some(format!("bloc {index} : {error}"));
            break;
        }
        times_us.push(start.elapsed().as_secs_f64() * 1e6);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(json!({
        "seconds": input.len() / RATE,
        "model_load_ms": load_ms,
        "timing": stats(&times_us),
        "abandoned": abandoned,
    }))
}

/// Médiane, p95, p99 et maximum, en millisecondes.
fn stats(times_us: &[f64]) -> Value {
    let mut sorted = times_us.to_vec();
    sorted.sort_by(f64::total_cmp);
    let pick = |p: f64| {
        let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len().max(1));
        sorted.get(rank - 1).copied().unwrap_or(0.0) / 1000.0
    };
    json!({
        "blocks": sorted.len(),
        "median_ms": round3(pick(0.5)),
        "p95_ms": round3(pick(0.95)),
        "p99_ms": round3(pick(0.99)),
        "max_ms": round3(pick(1.0)),
    })
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Décalage (en échantillons, de 0 à `max_lag`) qui maximise la corrélation
/// normalisée entre l'entrée et la sortie.
fn best_lag(input: &[f32], output: &[f32], max_lag: usize) -> (usize, f64) {
    let len = input.len().min(output.len()).saturating_sub(max_lag);
    let mut best = (0, f64::MIN);
    for lag in 0..=max_lag {
        let (mut xy, mut xx, mut yy) = (0f64, 0f64, 0f64);
        for n in 0..len {
            let (x, y) = (f64::from(input[n]), f64::from(output[n + lag]));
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

fn ms_since(start: Instant) -> f64 {
    round3(start.elapsed().as_secs_f64() * 1000.0)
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

/// Toutes les passes, assemblées en un rapport JSON.
fn measure(options: &Options) -> Result<Value> {
    let start = Instant::now();
    let mut filter = DeepFilter::new()?;
    let load_ms = ms_since(start);
    let latency = filter.latency_samples();

    // 60 s de voix et de bruit blanc (rapport signal sur bruit de 10 dB).
    let voice = synthetic_voice(60 * RATE);
    let noise = white_noise(rms(&voice) / 10f32.sqrt(), voice.len(), 2);
    let noisy: Vec<f32> = voice.iter().zip(&noise).map(|(v, n)| v + n).collect();
    let timing = run(&mut filter, &noisy);
    let window = 10 * RATE;
    let (lag, r) = best_lag(&noisy[..window], &timing.output[..window], 2400);

    let silence = run(&mut filter, &vec![0.0; options.silence_seconds * RATE]);
    let resumed = run(&mut filter, &noisy[..10 * RATE]);

    let (white_out_rms, reduction_db, white_invalid) = white_noise_pass(&mut filter);

    let start = Instant::now();
    drop(filter);
    let drop_ms = ms_since(start);
    let hosted = run_hosted(&noisy[..HOSTED_SECONDS * RATE])?;

    Ok(json!({
        "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        "cpu": cpu_name(),
        "block_samples": BLOCK,
        "model_load_ms": load_ms,
        "model_drop_ms": drop_ms,
        "timing_60s_voice_noise": stats(&timing.times_us),
        "hosted": hosted,
        "latency": {
            "reported_samples": latency,
            "reported_ms": round3(latency as f64 * 1000.0 / RATE as f64),
            "measured_samples": lag,
            "measured_ms": round3(lag as f64 * 1000.0 / RATE as f64),
            "correlation": round3(r),
        },
        "silence": {
            "seconds": options.silence_seconds,
            "invalid_samples": silence.invalid,
            "timing": stats(&silence.times_us),
            "after_silence_invalid_samples": resumed.invalid,
        },
        "white_noise_output_rms": f64::from(white_out_rms),
        "white_noise_reduction_db": reduction_db.map(round3),
        "invalid_samples_total": timing.invalid + silence.invalid + resumed.invalid + white_invalid,
    }))
}

fn print_summary(report: &Value) {
    let timing = &report["timing_60s_voice_noise"];
    let latency = &report["latency"];
    let silence = &report["silence"];
    println!("== T33 : réduction « Avancée » (DeepFilterNet 3), blocs de 10 ms ==");
    println!("machine : {} / {}", report["os"], report["cpu"]);
    println!(
        "modèle : chargé en {} ms, libéré en {} ms",
        report["model_load_ms"], report["model_drop_ms"]
    );
    println!(
        "temps par bloc (60 s voix+bruit) : médiane {} ms (< 2), p95 {} ms, p99 {} ms (< 4), max {} ms",
        timing["median_ms"], timing["p95_ms"], timing["p99_ms"], timing["max_ms"]
    );
    let hosted = &report["hosted"];
    println!(
        "par le thread du réducteur ({} s, comme le client) : médiane {} ms, p99 {} ms, max {} ms ; abandon : {}",
        hosted["seconds"],
        hosted["timing"]["median_ms"],
        hosted["timing"]["p99_ms"],
        hosted["timing"]["max_ms"],
        hosted["abandoned"]
    );
    println!(
        "latence : annoncée {} ms, retrouvée {} ms (r = {}) (≤ 40)",
        latency["reported_ms"], latency["measured_ms"], latency["correlation"]
    );
    println!(
        "silence de {} s : {} échantillons invalides, médiane {} ms, p99 {} ms ; après : {} invalides",
        silence["seconds"],
        silence["invalid_samples"],
        silence["timing"]["median_ms"],
        silence["timing"]["p99_ms"],
        silence["after_silence_invalid_samples"]
    );
    match report["white_noise_reduction_db"].as_f64() {
        Some(db) => println!("baisse d'un bruit blanc : {db} dB"),
        None => println!(
            "baisse d'un bruit blanc : non chiffrable, sortie nulle (valeur efficace {}) : \
             le bruit seul est entièrement retiré",
            report["white_noise_output_rms"]
        ),
    }
    println!(
        "échantillons invalides au total : {} (0)",
        report["invalid_samples_total"]
    );
}

fn main() -> Result<()> {
    let Some(options) = parse_args()? else {
        println!("{HELP}");
        return Ok(());
    };
    let report = measure(&options)?;
    print_summary(&report);
    let line = format!("T33_JSON {report}");
    println!("{line}");
    if let Some(path) = &options.out {
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(file, "{line}")?;
    }
    Ok(())
}
