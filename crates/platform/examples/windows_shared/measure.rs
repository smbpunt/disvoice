//! Mesures communes aux exemples T21 (jetable) : horloge haute résolution
//! (QPC), temps processeur du processus (et ses cycles) et d'un fil, mémoire, version de
//! Windows, cartes graphiques, centiles et ligne `T21_JSON`.
//!
//! Aucune valeur n'est inventée : un relevé qui échoue donne `None`, affiché
//! « non mesuré » et écrit `null`.

#![allow(dead_code)]

use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_DESC1, IDXGIFactory1};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes, OpenProcessToken,
};
use windows::core::{HSTRING, PCWSTR};

fn qpc_frequency() -> u64 {
    static FREQ: OnceLock<u64> = OnceLock::new();
    *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: écrit un entier ; ne peut pas échouer depuis Windows XP.
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1) as u64
    })
}

/// Valeur brute du compteur haute résolution (commun à tous les processus).
pub fn qpc() -> u64 {
    let mut c = 0i64;
    // SAFETY: écrit un entier ; ne peut pas échouer depuis Windows XP.
    let _ = unsafe { QueryPerformanceCounter(&mut c) };
    c.max(0) as u64
}

/// Horloge haute résolution en nanosecondes (même origine que
/// `SystemRelativeTime` des images capturées, en unités de 100 ns).
pub fn host_ns() -> u64 {
    qpc_to_ns(qpc())
}

pub fn qpc_to_ns(ticks: u64) -> u64 {
    let f = qpc_frequency();
    ((u128::from(ticks) * 1_000_000_000) / u128::from(f)) as u64
}

fn filetime_ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// Temps processeur (noyau + utilisateur) du fil courant.
pub fn thread_cpu_time() -> Option<Duration> {
    let (mut c, mut e, mut k, mut u) = Default::default();
    // SAFETY: pseudo-handle du fil courant ; quatre FILETIME valides.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) }.ok()?;
    Some(Duration::from_nanos(
        (filetime_ticks(k) + filetime_ticks(u)) * 100,
    ))
}

/// Temps processeur (noyau + utilisateur) du processus.
pub fn process_cpu_time() -> Option<Duration> {
    let (mut c, mut e, mut k, mut u) = Default::default();
    // SAFETY: pseudo-handle du processus courant ; quatre FILETIME valides.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.ok()?;
    Some(Duration::from_nanos(
        (filetime_ticks(k) + filetime_ticks(u)) * 100,
    ))
}

/// Cycles processeur consommés par le processus (`QueryProcessCycleTime`),
/// relevés à chaque changement de contexte : pas d'échantillonnage à
/// l'horloge système comme `GetProcessTimes`.
pub fn process_cycles() -> Option<u64> {
    let mut cycles = 0u64;
    // SAFETY: pseudo-handle du processus courant ; écrit un entier.
    unsafe {
        windows::Win32::System::WindowsProgramming::QueryProcessCycleTime(
            GetCurrentProcess(),
            &mut cycles,
        )
    }
    .ok()?;
    Some(cycles)
}

/// Fréquence nominale du premier processeur (`~MHz` du registre).
pub fn cpu_mhz() -> Option<u32> {
    reg_dword("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "~MHz")
}

/// Relevé du processeur du processus : temps (`GetProcessTimes`) et cycles
/// (`QueryProcessCycleTime`), pris ensemble.
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuSample {
    pub time: Option<Duration>,
    pub cycles: Option<u64>,
}

impl CpuSample {
    pub fn now() -> Self {
        Self {
            time: process_cpu_time(),
            cycles: process_cycles(),
        }
    }

    /// Consommation depuis `start`.
    pub fn since(&self, start: &CpuSample) -> CpuUsage {
        CpuUsage {
            seconds: start
                .time
                .zip(self.time)
                .map(|(a, b)| b.saturating_sub(a).as_secs_f64()),
            cycles: start
                .cycles
                .zip(self.cycles)
                .map(|(a, b)| b.saturating_sub(a)),
        }
    }
}

/// Consommation du processus entre deux relevés.
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuUsage {
    /// Temps processeur (noyau + utilisateur), en secondes.
    pub seconds: Option<f64>,
    /// Cycles processeur.
    pub cycles: Option<u64>,
}

impl CpuUsage {
    /// Cycles par seconde écoulée, en milliards (Gcycles/s). Pas converti
    /// en pourcentage : Microsoft déconseille de convertir les cycles en
    /// temps (fréquence variable). À comparer à `cpu_mhz` à titre indicatif.
    pub fn gcycles_per_s(&self, elapsed: f64) -> Option<f64> {
        self.cycles.map(|c| c as f64 / elapsed / 1e9)
    }

    /// Texte des cycles pour le récapitulatif.
    pub fn cycles_text(&self, elapsed: f64) -> String {
        format!(
            "cycles (QueryProcessCycleTime) : {} Gcycles/s, fréquence nominale {} (indicatif : Microsoft déconseille de convertir les cycles en temps)",
            text_opt(self.gcycles_per_s(elapsed), ""),
            cpu_mhz().map_or("non lue".into(), |m| format!("{m} MHz"))
        )
    }

    /// Champs JSON des cycles (sans accolades) : `"cpu_cycles":…,…`.
    pub fn cycles_json(&self, elapsed: f64) -> String {
        format!(
            "\"cpu_cycles\":{},\"cpu_gcycles_per_s\":{},\"cpu_mhz_nominal\":{}",
            self.cycles.map_or("null".into(), |c| c.to_string()),
            json_opt(self.gcycles_per_s(elapsed)),
            cpu_mhz().map_or("null".into(), |m| m.to_string())
        )
    }
}

/// Heure de création du processus, en unités de 100 ns depuis 1601 (UTC).
pub fn process_creation_filetime() -> Option<u64> {
    let (mut c, mut e, mut k, mut u) = Default::default();
    // SAFETY: pseudo-handle du processus courant ; quatre FILETIME valides.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.ok()?;
    Some(filetime_ticks(c))
}

/// Heure système précise, en unités de 100 ns depuis 1601 (UTC).
pub fn now_filetime() -> u64 {
    // SAFETY: rend une valeur, sans argument.
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime() };
    filetime_ticks(t)
}

/// Mémoire du processus : (ensemble de travail, mémoire privée), en octets.
pub fn process_memory() -> Option<(u64, u64)> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: structure de la taille annoncée dans `cb`, pseudo-handle courant.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    };
    ok.as_bool()
        .then_some((counters.WorkingSetSize as u64, counters.PrivateUsage as u64))
}

/// Le processus courant tourne-t-il en administrateur (jeton élevé) ?
pub fn is_elevated() -> Option<bool> {
    token_elevated(
        // SAFETY: pseudo-handle du processus courant.
        unsafe { GetCurrentProcess() },
    )
}

/// Jeton d'un processus élevé ? `None` si le jeton n'est pas lisible (cas
/// d'un processus élevé vu depuis un processus qui ne l'est pas).
pub fn token_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    // SAFETY: `process` est un handle valide ouvert avec au moins
    // PROCESS_QUERY_LIMITED_INFORMATION ; le jeton est fermé plus bas.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: tampon de la taille annoncée ; jeton ouvert ci-dessus.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    // SAFETY: handle ouvert par `OpenProcessToken`.
    let _ = unsafe { CloseHandle(token) };
    ok.ok()?;
    Some(elevation.TokenIsElevated != 0)
}

// ---------------------------------------------------------------------------
// Système et carte graphique
// ---------------------------------------------------------------------------

const CURRENT_VERSION: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";

fn reg_string(path: &str, name: &str) -> Option<String> {
    let path = HSTRING::from(path);
    let name = HSTRING::from(name);
    let mut buf = vec![0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: tampon de `len` octets ; chaînes terminées par zéro.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(path.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if rc.is_err() {
        return None;
    }
    let chars = (len as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    Some(s.trim_end_matches('\0').to_owned())
}

fn reg_dword(path: &str, name: &str) -> Option<u32> {
    let path = HSTRING::from(path);
    let name = HSTRING::from(name);
    let mut value = 0u32;
    let mut len = 4u32;
    // SAFETY: tampon de 4 octets pour un DWORD.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(path.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut len),
        )
    };
    rc.is_ok().then_some(value)
}

/// Numéro de build de Windows (22000 et plus : Windows 11).
pub fn windows_build() -> Option<u32> {
    reg_string(CURRENT_VERSION, "CurrentBuildNumber")?
        .parse()
        .ok()
}

/// Build minimale du bouclage audio par processus.
pub const PROCESS_LOOPBACK_BUILD: u32 = 20348;

/// « Windows 11 23H2 (build 22631.4460) ». `ProductName` dit « Windows 10 »
/// même sous Windows 11 : le nom vient du numéro de build.
pub fn windows_version() -> String {
    let build = windows_build();
    let family = match build {
        Some(b) if b >= 22000 => "Windows 11",
        Some(_) => "Windows 10",
        None => "Windows (build inconnue)",
    };
    let display = reg_string(CURRENT_VERSION, "DisplayVersion").unwrap_or_default();
    let ubr = reg_dword(CURRENT_VERSION, "UBR").map_or(String::new(), |u| format!(".{u}"));
    let edition = reg_string(CURRENT_VERSION, "EditionID").unwrap_or_default();
    format!(
        "{family} {display} {edition} (build {}{ubr})",
        build.map_or("?".into(), |b| b.to_string())
    )
}

/// Cartes graphiques vues par DXGI : (nom, fabricant, mémoire dédiée en Mio).
pub fn gpus() -> Vec<(String, u32, u64)> {
    let mut out = Vec::new();
    // SAFETY: fabrique DXGI créée puis parcourue ; chaque descripteur est
    // une structure remplie par DXGI.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return out;
        };
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc): Result<DXGI_ADAPTER_DESC1, _> = adapter.GetDesc1() else {
                continue;
            };
            // Adaptateur logiciel (« Microsoft Basic Render Driver ») ignoré.
            if desc.Flags & 2 != 0 {
                continue;
            }
            let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(128);
            out.push((
                String::from_utf16_lossy(&desc.Description[..end]),
                desc.VendorId,
                desc.DedicatedVideoMemory as u64 / (1024 * 1024),
            ));
        }
    }
    out
}

fn cpu_name() -> String {
    reg_string(
        "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
        "ProcessorNameString",
    )
    .map(|s| s.trim().to_owned())
    .unwrap_or_else(|| "processeur inconnu".into())
}

/// Description de la machine : processeur, cœurs, Windows, cartes graphiques.
pub fn machine() -> String {
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    let gpus = gpus()
        .iter()
        .map(|(name, vendor, mib)| format!("{name} [0x{vendor:04x}, {mib} Mio]"))
        .collect::<Vec<_>>()
        .join(" + ");
    format!(
        "{} ({cores} fils), {} ; GPU : {}",
        cpu_name(),
        windows_version(),
        if gpus.is_empty() {
            "non lu".into()
        } else {
            gpus
        }
    )
}

// ---------------------------------------------------------------------------
// Statistiques et sortie
// ---------------------------------------------------------------------------

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Résumé d'une série de durées (ms).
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
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "non mesuré".into(), |v| format!("{v:.2}{unit}"))
}

pub fn json_opt(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "null".into(), |v| format!("{v:.3}"))
}

pub fn json_bool(value: Option<bool>) -> String {
    value.map_or_else(|| "null".into(), |b| b.to_string())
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

/// Affiche la ligne `T21_JSON {...}` et l'ajoute au fichier `--out`.
pub fn emit_json(json: &str, out: Option<&std::path::Path>) {
    println!("T21_JSON {json}");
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

/// Initialise COM en multithread (MTA) pour le fil courant ; rendu au
/// système par `Drop`.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn mta() -> Self {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        // SAFETY: initialisation COM du fil courant, défaite dans `Drop`
        // si elle a réussi (S_OK ou S_FALSE). RPC_E_CHANGED_MODE (fil déjà
        // en STA) est toléré : on n'appelle alors pas `CoUninitialize`.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: équilibre le `CoInitializeEx` réussi de ce fil.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// Enveloppe pour passer d'un fil à l'autre une valeur que Rust ne sait pas
/// `Send` (objets COM, handles Win32, flux cpal).
///
/// Construite seulement par `SendCom::new` (`unsafe`) : chaque appelant
/// justifie dans son commentaire SAFETY pourquoi la valeur peut changer de
/// fil (objet libre de fil comme le périphérique D3D11 et ses textures, MFT
/// asynchrone, handle simple, ou valeur seulement gardée vivante).
pub struct SendCom<T>(T);

impl<T> SendCom<T> {
    /// # Safety
    ///
    /// `value` doit pouvoir être utilisée (ou au moins libérée) depuis un
    /// autre fil que celui qui l'a créée, et partagée entre fils si
    /// l'enveloppe l'est.
    pub unsafe fn new(value: T) -> Self {
        Self(value)
    }

    /// Accès par méthode : une fermeture capture alors l'enveloppe entière
    /// (et non le champ, qui n'est pas `Send`).
    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

// SAFETY: seule `SendCom::new` (unsafe) construit l'enveloppe ; chaque
// appelant y justifie le changement de fil.
unsafe impl<T> Send for SendCom<T> {}
// SAFETY: idem ; les appels concurrents ne visent que des objets libres de
// fil (périphérique D3D11 protégé par `SetMultithreadProtected`, mutex).
unsafe impl<T> Sync for SendCom<T> {}
