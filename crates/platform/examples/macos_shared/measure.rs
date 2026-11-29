//! Mesures communes aux exemples T20 (jetable) : horloge de l'hôte, temps
//! processeur du processus, d'un fil et des services du système qui font le
//! travail à notre place (VideoToolbox, ScreenCaptureKit), centiles, écriture
//! de la ligne `T20_JSON`.
//!
//! Aucune valeur n'est inventée : un relevé qui échoue donne `None`, affiché
//! « non mesuré » et écrit `null`.

#![allow(dead_code)]

use std::time::Duration;

/// Horloge de l'hôte en nanosecondes (`CLOCK_UPTIME_RAW`, la base de
/// `mach_absolute_time` et de l'horloge `CMClockGetHostTimeClock`).
pub fn host_ns() -> u64 {
    // SAFETY: `clock_gettime` remplit la structure fournie ; horloge
    // toujours disponible sur macOS.
    let ts = unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut ts);
        ts
    };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

/// Temps processeur du fil courant ; `None` si l'appel échoue.
pub fn thread_cpu_time() -> Option<Duration> {
    // SAFETY: `clock_gettime` remplit la structure fournie.
    let (rc, ts) = unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        let rc = libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts);
        (rc, ts)
    };
    (rc == 0).then(|| Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32))
}

/// Temps processeur du processus (utilisateur + système).
pub fn process_cpu_time() -> Option<Duration> {
    // SAFETY: `getrusage` remplit la structure fournie, initialisée à zéro.
    let (rc, usage) = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        let rc = libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        (rc, usage)
    };
    let tv = |t: libc::timeval| Duration::new(t.tv_sec as u64, t.tv_usec as u32 * 1_000);
    (rc == 0).then(|| tv(usage.ru_utime) + tv(usage.ru_stime))
}

/// Mémoire résidente et empreinte physique du processus, en octets.
pub fn process_memory() -> Option<(u64, u64)> {
    let info = pid_rusage(std::process::id() as i32)?;
    Some((info.ri_resident_size, info.ri_phys_footprint))
}

fn pid_rusage(pid: i32) -> Option<libc::rusage_info_v2> {
    // SAFETY: `proc_pid_rusage` remplit une `rusage_info_v2` (saveur V2) ;
    // il échoue (et on rend `None`) si le processus n'est pas lisible.
    unsafe {
        let mut info: libc::rusage_info_v2 = std::mem::zeroed();
        let rc = libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            (&mut info as *mut libc::rusage_info_v2).cast(),
        );
        (rc == 0).then_some(info)
    }
}

/// Temps processeur brut d'un processus selon `proc_pid_rusage`, dans
/// l'unité du noyau (ticks de `mach_absolute_time` sur Apple Silicon).
fn pid_cpu_raw(pid: i32) -> Option<u64> {
    pid_rusage(pid).map(|i| i.ri_user_time + i.ri_system_time)
}

/// Nom court d'un processus.
fn pid_name(pid: i32) -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: tampon de 256 octets dont la taille est passée.
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

fn all_pids() -> Vec<i32> {
    let mut pids = vec![0i32; 8192];
    // SAFETY: tampon de `pids.len()` entiers, taille passée en octets.
    let n = unsafe {
        libc::proc_listallpids(
            pids.as_mut_ptr().cast(),
            (pids.len() * std::mem::size_of::<i32>()) as i32,
        )
    };
    pids.truncate(n.max(0) as usize);
    pids.retain(|&p| p > 0);
    pids
}

/// Relevé du temps processeur des services du système qui travaillent pour
/// nous (encodeur et décodeur VideoToolbox hors processus, capture d'écran).
/// Les processus d'un autre utilisateur (WindowServer…) ne sont pas lisibles :
/// ils sont listés comme tels, sans chiffre.
#[derive(Clone, Debug, Default)]
pub struct HelperSnapshot {
    /// (nom, pid, temps brut) des processus lisibles.
    readable: Vec<(String, i32, u64)>,
    /// Noms des processus trouvés mais illisibles.
    unreadable: Vec<String>,
}

pub const HELPER_NAMES: &[&str] = &[
    "VTEncoderXPCService",
    "VTDecoderXPCService",
    "replayd",
    "WindowServer",
    "coreaudiod",
];

impl HelperSnapshot {
    pub fn take() -> Self {
        let mut snap = Self::default();
        for pid in all_pids() {
            let Some(name) = pid_name(pid) else { continue };
            if !HELPER_NAMES.iter().any(|h| name == *h) {
                continue;
            }
            match pid_cpu_raw(pid) {
                Some(raw) => snap.readable.push((name, pid, raw)),
                None => snap.unreadable.push(name),
            }
        }
        snap
    }
}

/// Facteur qui convertit le temps brut de `proc_pid_rusage` en secondes,
/// étalonné sur notre propre processus (comparé à `getrusage`). `None` si
/// l'étalonnage échoue.
pub fn rusage_scale() -> Option<f64> {
    // Un peu de travail pour que les deux relevés soient significatifs.
    let start = std::time::Instant::now();
    let mut x = 0u64;
    while start.elapsed() < Duration::from_millis(200) {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
    }
    std::hint::black_box(x);
    let raw = pid_cpu_raw(std::process::id() as i32)? as f64;
    let secs = process_cpu_time()?.as_secs_f64();
    (raw > 0.0 && secs > 0.0).then(|| secs / raw)
}

/// Temps processeur consommé par chaque service entre deux relevés, en
/// secondes. Un service qui apparaît en cours de route compte depuis 0.
/// Temps processeur par service (s), et services non mesurés.
pub type HelperCpu = (Vec<(String, f64)>, Vec<String>);

pub fn helper_cpu(before: &HelperSnapshot, after: &HelperSnapshot, scale: f64) -> HelperCpu {
    let mut per_name: Vec<(String, f64)> = Vec::new();
    for (name, pid, raw_after) in &after.readable {
        let raw_before = before
            .readable
            .iter()
            .find(|(_, p, _)| p == pid)
            .map_or(0, |(_, _, r)| *r);
        let secs = raw_after.saturating_sub(raw_before) as f64 * scale;
        match per_name.iter_mut().find(|(n, _)| n == name) {
            Some((_, total)) => *total += secs,
            None => per_name.push((name.clone(), secs)),
        }
    }
    // Services attendus mais absents de la liste lisible : processus d'un
    // autre utilisateur (nom ou compteurs illisibles) ou pas lancés.
    let mut unreadable = after.unreadable.clone();
    for name in HELPER_NAMES {
        if !per_name.iter().any(|(n, _)| n == name) {
            unreadable.push((*name).to_owned());
        }
    }
    unreadable.sort();
    unreadable.dedup();
    (per_name, unreadable)
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Résumé d'une série de durées (ms) : (nombre, médiane, p95, p99, max).
pub struct Stats {
    pub count: usize,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    pub mean: f64,
}

impl Stats {
    pub fn of(values: &[f64]) -> Self {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let mean = if sorted.is_empty() {
            f64::NAN
        } else {
            sorted.iter().sum::<f64>() / sorted.len() as f64
        };
        Self {
            count: sorted.len(),
            p50: percentile(&sorted, 50.0),
            p95: percentile(&sorted, 95.0),
            p99: percentile(&sorted, 99.0),
            max: sorted.last().copied().unwrap_or(f64::NAN),
            mean,
        }
    }

    pub fn text(&self) -> String {
        if self.count == 0 {
            return "non mesuré (aucune valeur)".into();
        }
        format!(
            "médiane {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms, moyenne {:.2} ms ({} valeurs)",
            self.p50, self.p95, self.p99, self.max, self.mean, self.count
        )
    }

    pub fn json(&self) -> String {
        if self.count == 0 {
            return "null".into();
        }
        format!(
            "{{\"n\":{},\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"p99_ms\":{:.3},\"max_ms\":{:.3},\"mean_ms\":{:.3}}}",
            self.count, self.p50, self.p95, self.p99, self.max, self.mean
        )
    }
}

pub fn text_opt(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "non mesuré".into(), |v| format!("{v:.2}{unit}"))
}

pub fn json_opt(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "null".into(), |v| format!("{v:.3}"))
}

pub fn json_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Description de la machine (modèle de puce, version de macOS), pour les
/// récapitulatifs : le critère de processeur est prévu pour un M1.
pub fn machine() -> String {
    let sysctl = |name: &str| {
        std::process::Command::new("sysctl")
            .args(["-n", name])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let os = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    format!(
        "{} ({} cœurs), macOS {os}",
        sysctl("machdep.cpu.brand_string"),
        sysctl("hw.ncpu")
    )
}

/// Affiche la ligne `<préfixe>_JSON {...}` et l'ajoute au fichier `--out`.
pub fn emit_json(prefix: &str, json: &str, out: Option<&std::path::Path>) {
    println!("{prefix}_JSON {json}");
    if let Some(out) = out {
        use std::io::Write as _;
        let written = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(out)
            .and_then(|mut file| writeln!(file, "{json}"));
        if let Err(error) = written {
            eprintln!("écriture de {} : {error}", out.display());
        }
    }
}
