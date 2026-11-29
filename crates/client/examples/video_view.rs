//! Prototype T18 (jetable, branche `proto/v1.2`) : affichage d'images NV12
//! 1080p générées dans GPUI 0.2.2, et mesure de ce que ça coûte.
//!
//! - macOS : `surface()` avec un `CVPixelBuffer` NV12 (pool IOSurface).
//! - Windows (et `--path image` partout) : conversion NV12 → BGRA,
//!   `RenderImage` affichée par `img()`, et `drop_image` de l'image
//!   précédente à chaque trame.
//!
//! Une mire animée (barres qui défilent, carré qui rebondit, numéro d'image
//! incrusté) est produite par un fil à part, au rythme demandé, comme le
//! ferait un décodeur. L'affichage prend toujours la dernière image.
//!
//! À la fin (durée écoulée, Échap, Q ou fermeture de la fenêtre), l'exemple
//! écrit un récapitulatif texte puis une ligne JSON qui commence par
//! `T18_JSON ` : images produites et affichées, intervalle entre images
//! affichées, images par seconde réelles, temps processeur du processus et
//! mémoire résidente relevée toutes les 10 s.
//!
//! ```text
//! cargo run --release -p disvoice-client --example video_view -- --fps 60 --mode fullscreen
//! ```

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use gpui::{
    App, AppContext as _, Application, AsyncApp, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render,
    RenderImage, Styled as _, StyledImage as _, Timer, Window, WindowBounds, WindowOptions, div,
    img, px, rgb, size,
};

// ---------------------------------------------------------------------------
// Ligne de commande
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Mode {
    /// Fenêtre de 1280 × 720 points.
    Window,
    /// Vidéo dans une seconde fenêtre, en plein écran.
    Fullscreen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum RenderPath {
    /// `surface()` + `CVPixelBuffer` (macOS seulement).
    Surface,
    /// Conversion BGRA + `RenderImage` + `img()` + `drop_image` (chemin Windows).
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Resolution {
    #[value(name = "1080p")]
    P1080,
    #[value(name = "720p")]
    P720,
}

impl Resolution {
    fn dimensions(self) -> (usize, usize) {
        match self {
            Resolution::P1080 => (1920, 1080),
            Resolution::P720 => (1280, 720),
        }
    }
}

/// Prototype T18 : affichage vidéo NV12 dans GPUI, avec mesures.
#[derive(Parser, Debug, Clone)]
struct Args {
    /// Images produites par seconde.
    #[arg(long, default_value_t = 30, value_parser = parse_fps)]
    fps: u32,
    /// Fenêtre ou plein écran (fenêtre à part).
    #[arg(long, value_enum, default_value_t = Mode::Window)]
    mode: Mode,
    /// Durée de la mesure, en secondes.
    #[arg(long, default_value_t = 600)]
    duration: u64,
    /// Chemin d'affichage. Par défaut : `surface` sur macOS, `image` ailleurs.
    #[arg(long, value_enum)]
    path: Option<RenderPath>,
    /// Taille des images produites (720p : repli prévu sous Windows).
    #[arg(long, value_enum, default_value_t = Resolution::P1080)]
    resolution: Resolution,
    /// Fichier où ajouter la ligne JSON du récapitulatif.
    #[arg(long)]
    out: Option<std::path::PathBuf>,
}

fn parse_fps(value: &str) -> Result<u32, String> {
    match value {
        "30" => Ok(30),
        "60" => Ok(60),
        _ => Err("30 ou 60".into()),
    }
}

fn default_path() -> RenderPath {
    if cfg!(target_os = "macos") {
        RenderPath::Surface
    } else {
        RenderPath::Image
    }
}

// ---------------------------------------------------------------------------
// Mire NV12
// ---------------------------------------------------------------------------

/// Image NV12 en mémoire, comme la rendrait un décodeur.
struct Nv12 {
    width: usize,
    height: usize,
    y: Vec<u8>,
    uv: Vec<u8>,
}

/// BT.601 pleine échelle (le `CVPixelBuffer` est en `FullRange`).
fn rgb_to_yuv(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let u = -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0;
    let v = 0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0;
    let clamp = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    (clamp(y), clamp(u), clamp(v))
}

/// Chiffres 3 × 5, une ligne par octet (3 bits de poids faible).
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];
const DIGIT_SCALE: usize = 12;
const COUNTER_DIGITS: usize = 7;

/// Génère la mire : lignes de base calculées une fois (doublées pour que le
/// défilement soit une simple copie), puis carré et compteur par image.
struct Pattern {
    width: usize,
    height: usize,
    bars_y: Vec<u8>,
    bars_uv: Vec<u8>,
    ramp_y: Vec<u8>,
    ramp_uv: Vec<u8>,
}

impl Pattern {
    fn new(width: usize, height: usize) -> Self {
        const BARS: [(u8, u8, u8); 8] = [
            (191, 191, 191),
            (191, 191, 0),
            (0, 191, 191),
            (0, 191, 0),
            (191, 0, 191),
            (191, 0, 0),
            (0, 0, 191),
            (16, 16, 16),
        ];
        let mut bars_y = vec![0; width * 2];
        let mut bars_uv = vec![0; width * 2];
        let mut ramp_y = vec![0; width * 2];
        // Rampe de gris : chroma neutre.
        let ramp_uv = vec![128; width * 2];
        for x in 0..width * 2 {
            let column = x % width;
            let (r, g, b) = BARS[column * 8 / width];
            let (y, u, v) = rgb_to_yuv(r, g, b);
            bars_y[x] = y;
            ramp_y[x] = (column * 255 / (width - 1)) as u8;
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
            ramp_y,
            ramp_uv,
        }
    }

    fn blank(&self) -> Nv12 {
        Nv12 {
            width: self.width,
            height: self.height,
            y: vec![0; self.width * self.height],
            uv: vec![128; self.width * self.height / 2],
        }
    }

    fn render(&self, index: u64, out: &mut Nv12) {
        let (w, h) = (self.width, self.height);
        let offset = ((index as usize) * 8) % w; // pair : la chroma reste alignée
        let split = h * 2 / 3;
        for (row, line) in out.y.chunks_exact_mut(w).enumerate() {
            let base = if row < split {
                &self.bars_y
            } else {
                &self.ramp_y
            };
            line.copy_from_slice(&base[offset..offset + w]);
        }
        for (row, line) in out.uv.chunks_exact_mut(w).enumerate() {
            let base = if row * 2 < split {
                &self.bars_uv
            } else {
                &self.ramp_uv
            };
            line.copy_from_slice(&base[offset..offset + w]);
        }

        // Carré blanc qui rebondit (position calculée depuis le numéro).
        let side = h / 8;
        let travel_x = (w - side) as u64;
        let travel_y = (h - side) as u64;
        let bounce = |t: u64, span: u64| {
            let p = t % (2 * span);
            if p < span { p } else { 2 * span - p }
        };
        let sx = (bounce(index * 7, travel_x) as usize) & !1;
        let sy = (bounce(index * 5, travel_y) as usize) & !1;
        self.fill_rect(out, sx, sy, side, side, (235, 128, 128));

        // Compteur d'images incrusté, en haut à gauche, sur fond noir.
        let digit_w = 3 * DIGIT_SCALE;
        let digit_h = 5 * DIGIT_SCALE;
        let gap = DIGIT_SCALE;
        let margin = 2 * DIGIT_SCALE;
        let box_w = COUNTER_DIGITS * (digit_w + gap) + gap;
        let box_h = digit_h + 2 * gap;
        self.fill_rect(out, margin, margin, box_w, box_h, (0, 128, 128));
        let mut value = index;
        for slot in (0..COUNTER_DIGITS).rev() {
            let digit = DIGITS[(value % 10) as usize];
            value /= 10;
            let x0 = margin + gap + slot * (digit_w + gap);
            let y0 = margin + gap;
            for (dy, bits) in digit.iter().enumerate() {
                for dx in 0..3 {
                    if bits & (0b100 >> dx) != 0 {
                        self.fill_rect(
                            out,
                            x0 + dx * DIGIT_SCALE,
                            y0 + dy * DIGIT_SCALE,
                            DIGIT_SCALE,
                            DIGIT_SCALE,
                            (255, 128, 128),
                        );
                    }
                }
            }
        }
    }

    /// Rectangle plein ; `x`, `y`, `w`, `h` pairs (alignement de la chroma).
    fn fill_rect(&self, out: &mut Nv12, x: usize, y: usize, w: usize, h: usize, yuv: (u8, u8, u8)) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for row in y..y_end {
            out.y[row * self.width + x..row * self.width + x_end].fill(yuv.0);
        }
        for row in y / 2..y_end / 2 {
            let line = &mut out.uv[row * self.width + x..row * self.width + x_end];
            for pair in line.as_chunks_mut::<2>().0 {
                *pair = [yuv.1, yuv.2];
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Conversion NV12 → BGRA (chemin Windows)
// ---------------------------------------------------------------------------

/// BT.601 pleine échelle, virgule fixe sur 16 bits. Deux lignes de luma par
/// ligne de chroma, deux pixels par couple U/V.
fn nv12_to_bgra(src: &Nv12, dst: &mut [u8]) {
    let w = src.width;
    let clamp = |x: i32| x.clamp(0, 255) as u8;
    for (pair_row, uv_line) in src.uv.chunks_exact(w).enumerate() {
        for half in 0..2 {
            let row = pair_row * 2 + half;
            let y_line = &src.y[row * w..(row + 1) * w];
            let out_line = &mut dst[row * w * 4..(row + 1) * w * 4];
            for ((ys, uv), px4) in y_line
                .as_chunks::<2>()
                .0
                .iter()
                .zip(uv_line.as_chunks::<2>().0)
                .zip(out_line.as_chunks_mut::<8>().0)
            {
                let u = i32::from(uv[0]) - 128;
                let v = i32::from(uv[1]) - 128;
                let dr = (91_881 * v) >> 16;
                let dg = (22_554 * u + 46_802 * v) >> 16;
                let db = (116_130 * u) >> 16;
                for (i, &luma) in ys.iter().enumerate() {
                    let l = i32::from(luma);
                    px4[i * 4] = clamp(l + db);
                    px4[i * 4 + 1] = clamp(l - dg);
                    px4[i * 4 + 2] = clamp(l + dr);
                    px4[i * 4 + 3] = 255;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Images prêtes à afficher
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod mac {
    use core_foundation::base::{CFType, TCFType as _};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_video::pixel_buffer::{
        CVPixelBuffer, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey,
        kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
        kCVPixelBufferWidthKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    };
    use core_video::pixel_buffer_pool::CVPixelBufferPool;

    use super::Nv12;

    /// `CVPixelBuffer` envoyé du fil producteur au fil principal.
    #[derive(Clone)]
    pub struct SendPixelBuffer(pub CVPixelBuffer);

    // SAFETY: les objets Core Foundation ont un compteur de références
    // atomique ; le tampon n'est plus écrit après son envoi (le producteur en
    // prend un neuf dans le pool à chaque image).
    unsafe impl Send for SendPixelBuffer {}

    /// Pool de `CVPixelBuffer` NV12 adossés à des IOSurface, comme ceux d'un
    /// décodeur VideoToolbox.
    pub struct SurfaceUploader {
        pool: CVPixelBufferPool,
    }

    impl SurfaceUploader {
        pub fn new(width: usize, height: usize) -> anyhow::Result<Self> {
            // SAFETY: lecture de constantes `CFStringRef` exportées par CoreVideo.
            let key = |k| unsafe { CFString::wrap_under_get_rule(k) };
            let io_surface: CFDictionary<CFString, CFType> = CFDictionary::from_CFType_pairs(&[]);
            let attributes = CFDictionary::from_CFType_pairs(&[
                (
                    key(unsafe { kCVPixelBufferPixelFormatTypeKey }),
                    CFNumber::from(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange as i64)
                        .as_CFType(),
                ),
                (
                    key(unsafe { kCVPixelBufferWidthKey }),
                    CFNumber::from(width as i64).as_CFType(),
                ),
                (
                    key(unsafe { kCVPixelBufferHeightKey }),
                    CFNumber::from(height as i64).as_CFType(),
                ),
                (
                    key(unsafe { kCVPixelBufferIOSurfacePropertiesKey }),
                    io_surface.as_CFType(),
                ),
                (
                    key(unsafe { kCVPixelBufferMetalCompatibilityKey }),
                    CFBoolean::true_value().as_CFType(),
                ),
            ]);
            let pool = CVPixelBufferPool::new(None, Some(&attributes))
                .map_err(|status| anyhow::anyhow!("CVPixelBufferPoolCreate : {status}"))?;
            Ok(Self { pool })
        }

        /// Copie l'image dans un tampon du pool (une copie par image, comme
        /// prévu entre les traits en V1.2).
        pub fn upload(&self, frame: &Nv12) -> anyhow::Result<SendPixelBuffer> {
            let buffer = self.pool.create_pixel_buffer().map_err(|status| {
                anyhow::anyhow!("CVPixelBufferPoolCreatePixelBuffer : {status}")
            })?;
            let status = buffer.lock_base_address(0);
            anyhow::ensure!(status == 0, "CVPixelBufferLockBaseAddress : {status}");
            for (plane, src, rows) in [
                (0, &frame.y, frame.height),
                (1, &frame.uv, frame.height / 2),
            ] {
                let stride = buffer.get_bytes_per_row_of_plane(plane);
                // SAFETY: le tampon est verrouillé ; le plan fait `stride`
                // octets × `rows` lignes (taille demandée au pool), et chaque
                // ligne source fait `frame.width` octets ≤ `stride`.
                unsafe {
                    let base = buffer.get_base_address_of_plane(plane).cast::<u8>();
                    for (row, line) in src.chunks_exact(frame.width).take(rows).enumerate() {
                        std::ptr::copy_nonoverlapping(
                            line.as_ptr(),
                            base.add(row * stride),
                            line.len(),
                        );
                    }
                }
            }
            buffer.unlock_base_address(0);
            Ok(SendPixelBuffer(buffer))
        }
    }
}

/// Contenu d'une image prête pour GPUI.
enum Picture {
    #[cfg(target_os = "macos")]
    Surface(mac::SendPixelBuffer),
    Image(Arc<RenderImage>),
}

struct DisplayFrame {
    index: u64,
    picture: Picture,
}

/// Prépare chaque image produite selon le chemin d'affichage choisi.
enum Uploader {
    #[cfg(target_os = "macos")]
    Surface(mac::SurfaceUploader),
    Image,
}

impl Uploader {
    fn new(path: RenderPath, width: usize, height: usize) -> anyhow::Result<Self> {
        match path {
            #[cfg(target_os = "macos")]
            RenderPath::Surface => Ok(Uploader::Surface(mac::SurfaceUploader::new(width, height)?)),
            #[cfg(not(target_os = "macos"))]
            RenderPath::Surface => {
                let _ = (width, height);
                anyhow::bail!("--path surface n'existe que sur macOS")
            }
            RenderPath::Image => Ok(Uploader::Image),
        }
    }

    fn upload(&self, frame: &Nv12) -> anyhow::Result<Picture> {
        match self {
            #[cfg(target_os = "macos")]
            Uploader::Surface(uploader) => Ok(Picture::Surface(uploader.upload(frame)?)),
            Uploader::Image => {
                // RenderImage possède son tampon : une allocation par image.
                let mut bgra = vec![0u8; frame.width * frame.height * 4];
                nv12_to_bgra(frame, &mut bgra);
                let buffer =
                    image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, bgra)
                        .ok_or_else(|| anyhow::anyhow!("tampon BGRA de taille inattendue"))?;
                Ok(Picture::Image(Arc::new(RenderImage::new([
                    image::Frame::new(buffer),
                ]))))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Mesures du processus
// ---------------------------------------------------------------------------

/// Temps processeur du fil courant (sert à isoler la génération de la mire,
/// qui n'existe pas dans le produit). `None` si l'appel système échoue : la
/// mesure est alors marquée absente, jamais remplacée par 0.
#[cfg(unix)]
fn thread_cpu_time() -> Option<Duration> {
    // SAFETY: `clock_gettime` remplit la structure fournie.
    let (rc, ts) = unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        let rc = libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts);
        (rc, ts)
    };
    (rc == 0).then(|| Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32))
}

/// Somme de deux durées Windows (unités de 100 ns).
#[cfg(windows)]
fn kernel_plus_user(
    kernel: windows_sys::Win32::Foundation::FILETIME,
    user: windows_sys::Win32::Foundation::FILETIME,
) -> Duration {
    let ticks = |t: windows_sys::Win32::Foundation::FILETIME| {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    };
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

#[cfg(windows)]
fn thread_cpu_time() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: pseudo-handle du fil courant ; quatre FILETIME valides.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then(|| kernel_plus_user(kernel, user))
}

/// Temps processeur du processus (utilisateur + système) ; `None` si
/// l'appel système échoue.
#[cfg(unix)]
fn process_cpu_time() -> Option<Duration> {
    // SAFETY: `getrusage` remplit la structure fournie, initialisée à zéro.
    let (rc, usage) = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        let rc = libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        (rc, usage)
    };
    let tv = |t: libc::timeval| Duration::new(t.tv_sec as u64, t.tv_usec as u32 * 1_000);
    (rc == 0).then(|| tv(usage.ru_utime) + tv(usage.ru_stime))
}

#[cfg(windows)]
fn process_cpu_time() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: pseudo-handle du processus courant ; quatre FILETIME valides.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then(|| kernel_plus_user(kernel, user))
}

/// Mémoire du processus, en octets : résidente, et « privée » (empreinte
/// physique sur macOS, `PrivateUsage` sous Windows).
#[derive(Clone, Copy, Debug)]
struct MemorySample {
    at_s: f64,
    resident: u64,
    private: u64,
}

/// Relevé mémoire ; `None` si l'appel système échoue (jamais de valeur
/// inventée : l'échec est compté et affiché).
fn memory_sample(at_s: f64) -> Option<MemorySample> {
    let (resident, private) = process_memory()?;
    Some(MemorySample {
        at_s,
        resident,
        private,
    })
}

#[cfg(target_os = "macos")]
fn process_memory() -> Option<(u64, u64)> {
    // SAFETY: `proc_pid_rusage` remplit une `rusage_info_v2` (saveur V2) du
    // processus courant.
    unsafe {
        let mut info: libc::rusage_info_v2 = std::mem::zeroed();
        let rc = libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V2,
            (&mut info as *mut libc::rusage_info_v2).cast(),
        );
        if rc != 0 {
            return None;
        }
        Some((info.ri_resident_size, info.ri_phys_footprint))
    }
}

#[cfg(windows)]
fn process_memory() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: structure de la taille annoncée dans `cb`, pseudo-handle courant.
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        );
        if ok == 0 {
            return None;
        }
        Some((counters.WorkingSetSize as u64, counters.PrivateUsage as u64))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn process_memory() -> Option<(u64, u64)> {
    None
}

// ---------------------------------------------------------------------------
// État partagé producteur → interface
// ---------------------------------------------------------------------------

struct Shared {
    /// Dernière image produite, pas encore prise par l'interface.
    mailbox: Mutex<Option<DisplayFrame>>,
    produced: AtomicU64,
    /// Images remplacées dans la boîte avant que l'interface les prenne.
    overwritten: AtomicU64,
    /// Échéances manquées par le producteur (génération trop lente).
    late: AtomicU64,
    /// Temps processeur passé à dessiner la mire (synthétique), en µs.
    generation_cpu_us: AtomicU64,
    /// Temps processeur total du fil producteur (mire + préparation), en µs.
    producer_cpu_us: AtomicU64,
    /// Un relevé de temps processeur du fil producteur a échoué : les deux
    /// compteurs ci-dessus sont alors déclarés absents.
    thread_cpu_failed: AtomicBool,
    stop: AtomicBool,
}

/// Ajoute au compteur le temps processeur du fil écoulé depuis `before`, ou
/// marque la mesure absente si un relevé a échoué.
fn add_thread_cpu(shared: &Shared, counter: &AtomicU64, before: Option<Duration>) {
    match before.zip(thread_cpu_time()) {
        Some((start, end)) => {
            counter.fetch_add(
                end.saturating_sub(start).as_micros() as u64,
                Ordering::Relaxed,
            );
        }
        None => shared.thread_cpu_failed.store(true, Ordering::Relaxed),
    }
}

fn spawn_producer(
    args: &Args,
    path: RenderPath,
    shared: Arc<Shared>,
    wake: async_channel::Sender<()>,
) -> anyhow::Result<std::thread::JoinHandle<()>> {
    let (width, height) = args.resolution.dimensions();
    let period = Duration::from_secs_f64(1.0 / f64::from(args.fps));
    // Le pool CoreVideo n'est pas `Send` : il est créé dans le fil qui s'en
    // sert, et le résultat de sa création revient par ce canal.
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<anyhow::Result<()>>(1);
    let handle = std::thread::Builder::new()
        .name("producteur".into())
        .spawn(move || {
            let uploader = match Uploader::new(path, width, height) {
                Ok(uploader) => {
                    let _ = ready_tx.send(Ok(()));
                    uploader
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                    return;
                }
            };
            let pattern = Pattern::new(width, height);
            let mut scratch = pattern.blank();
            let mut next = Instant::now();
            let mut index = 0u64;
            while !shared.stop.load(Ordering::Relaxed) {
                let before = thread_cpu_time();
                pattern.render(index, &mut scratch);
                add_thread_cpu(&shared, &shared.generation_cpu_us, before);
                let picture = match uploader.upload(&scratch) {
                    Ok(picture) => picture,
                    Err(error) => {
                        eprintln!("préparation de l'image {index} : {error:#}");
                        shared.stop.store(true, Ordering::Relaxed);
                        break;
                    }
                };
                let previous = shared
                    .mailbox
                    .lock()
                    .map(|mut slot| slot.replace(DisplayFrame { index, picture }))
                    .unwrap_or(None);
                if previous.is_some() {
                    shared.overwritten.fetch_add(1, Ordering::Relaxed);
                }
                drop(previous);
                shared.produced.fetch_add(1, Ordering::Relaxed);
                let _ = wake.try_send(());
                add_thread_cpu(&shared, &shared.producer_cpu_us, before);
                index += 1;

                next += period;
                let now = Instant::now();
                if next > now {
                    std::thread::sleep(next - now);
                } else {
                    // Pas de rattrapage en rafale : on repart de maintenant.
                    shared.late.fetch_add(1, Ordering::Relaxed);
                    next = now;
                }
            }
        })?;
    ready_rx
        .recv()
        .map_err(|_| anyhow::anyhow!("le fil producteur s'est arrêté au démarrage"))??;
    Ok(handle)
}

// ---------------------------------------------------------------------------
// Vue vidéo
// ---------------------------------------------------------------------------

struct VideoView {
    current: Option<DisplayFrame>,
    /// Numéro de la dernière image passée dans un `render`.
    last_rendered: Option<u64>,
    /// Image affichée à la trame précédente, à retirer de l'atlas.
    rendered_image: Option<Arc<RenderImage>>,
    /// Instants où une nouvelle image a été dessinée.
    shown_at: Vec<Instant>,
    /// Images reçues mais remplacées avant d'avoir été dessinées.
    replaced_unrendered: u64,
    focus: FocusHandle,
    on_quit: Arc<dyn Fn(&mut App)>,
}

impl VideoView {
    fn new(capacity: usize, on_quit: Arc<dyn Fn(&mut App)>, cx: &mut Context<Self>) -> Self {
        Self {
            current: None,
            last_rendered: None,
            rendered_image: None,
            shown_at: Vec::with_capacity(capacity),
            replaced_unrendered: 0,
            focus: cx.focus_handle(),
            on_quit,
        }
    }

    fn push(&mut self, frame: DisplayFrame, cx: &mut Context<Self>) {
        if let Some(old) = self.current.replace(frame)
            && self.last_rendered != Some(old.index)
        {
            self.replaced_unrendered += 1;
        }
        cx.notify();
    }
}

impl Render for VideoView {
    // Hors macOS, `Picture` n'a que la variante `Image` : le `if let` plus
    // bas est alors irréfutable.
    #[cfg_attr(not(target_os = "macos"), allow(irrefutable_let_patterns))]
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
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
        let Some(frame) = &self.current else {
            return root;
        };
        if self.last_rendered != Some(frame.index) {
            self.last_rendered = Some(frame.index);
            self.shown_at.push(now);
            if let Picture::Image(image) = &frame.picture
                && let Some(old) = self.rendered_image.replace(image.clone())
            {
                // Retire l'image précédente de l'atlas de la fenêtre.
                let _ = window.drop_image(old);
            }
        }
        match &frame.picture {
            #[cfg(target_os = "macos")]
            Picture::Surface(buffer) => root.child(
                gpui::surface(buffer.0.clone())
                    .object_fit(ObjectFit::Contain)
                    .size_full(),
            ),
            Picture::Image(image) => root.child(
                img(image.clone())
                    .object_fit(ObjectFit::Contain)
                    .size_full(),
            ),
        }
    }
}

/// Fenêtre principale en mode plein écran : texte fixe, jamais redessiné.
struct StatusView {
    text: String,
}

impl Render for StatusView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .bg(rgb(0x202020))
            .text_color(rgb(0xffffff))
            .child(self.text.clone())
    }
}

// ---------------------------------------------------------------------------
// Récapitulatif
// ---------------------------------------------------------------------------

struct Run {
    args: Args,
    path: RenderPath,
    shared: Arc<Shared>,
    started: Instant,
    /// `None` si le relevé de départ a échoué.
    cpu_start: Option<Duration>,
    memory: Arc<Mutex<Vec<MemorySample>>>,
    video: Option<Entity<VideoView>>,
    /// Relevés mémoire qui ont échoué (aucune valeur inventée à leur place).
    memory_failures: Arc<AtomicU64>,
    finished: bool,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Valeur mesurée, ou « non mesuré » si l'appel système a échoué.
fn text_opt(value: Option<f64>) -> String {
    value.map_or_else(|| "non mesuré".into(), |v| format!("{v:.1}"))
}

/// Valeur mesurée, ou `null` dans la ligne JSON.
fn json_opt(value: Option<f64>) -> String {
    value.map_or_else(|| "null".into(), |v| format!("{v:.2}"))
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn finish(run: &Arc<Mutex<Run>>, reason: &str, cx: &mut App) {
    let Ok(mut run) = run.lock() else { return };
    if run.finished {
        return;
    }
    run.finished = true;
    let elapsed = run.started.elapsed().as_secs_f64();
    let cpu_end = process_cpu_time();
    // Relevé mémoire final avant tout calcul du récapitulatif (copie des
    // horodatages, tri des intervalles), qui gonflerait la valeur.
    let mut samples = run.memory.lock().map(|m| m.clone()).unwrap_or_default();
    let mut memory_failures = run.memory_failures.load(Ordering::Relaxed);
    match memory_sample(elapsed) {
        Some(sample) => samples.push(sample),
        None => memory_failures += 1,
    }
    run.shared.stop.store(true, Ordering::Relaxed);
    let cpu = run
        .cpu_start
        .zip(cpu_end)
        .map(|(start, end)| end.saturating_sub(start).as_secs_f64());

    let (shown_at, replaced_unrendered) = run
        .video
        .as_ref()
        .map(|video| {
            let view = video.read(cx);
            (view.shown_at.clone(), view.replaced_unrendered)
        })
        .unwrap_or_default();
    let produced = run.shared.produced.load(Ordering::Relaxed);
    let overwritten = run.shared.overwritten.load(Ordering::Relaxed);
    let late = run.shared.late.load(Ordering::Relaxed);
    let thread_cpu_ok = !run.shared.thread_cpu_failed.load(Ordering::Relaxed);
    let thread_secs =
        |counter: &AtomicU64| thread_cpu_ok.then(|| counter.load(Ordering::Relaxed) as f64 / 1e6);
    let generation_cpu = thread_secs(&run.shared.generation_cpu_us);
    let producer_cpu = thread_secs(&run.shared.producer_cpu_us);
    let pct = |secs: f64| secs / elapsed * 100.0;
    let generation_pct = generation_cpu.map(pct);
    let producer_pct = producer_cpu.map(pct);
    let without_generation_pct = cpu.zip(generation_cpu).map(|(c, g)| pct(c - g));
    let displayed = shown_at.len() as u64;

    let mut intervals: Vec<f64> = shown_at
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0)
        .collect();
    let mean = if intervals.is_empty() {
        0.0
    } else {
        intervals.iter().sum::<f64>() / intervals.len() as f64
    };
    intervals.sort_by(f64::total_cmp);
    let p95 = percentile(&intervals, 95.0);
    let p99 = percentile(&intervals, 99.0);
    let max = intervals.last().copied().unwrap_or(0.0);
    let target_ms = 1000.0 / f64::from(run.args.fps);
    let over_2x = intervals.iter().filter(|&&i| i > 2.0 * target_ms).count();
    // Images par seconde entre la première et la dernière image affichée.
    let fps_real = match (shown_at.first(), shown_at.last()) {
        (Some(first), Some(last)) if displayed > 1 => {
            (displayed - 1) as f64 / (*last - *first).as_secs_f64()
        }
        _ => 0.0,
    };
    let cpu_pct = cpu.map(pct);
    let rss: Vec<u64> = samples.iter().map(|s| s.resident).collect();
    let rss_min = rss.iter().copied().min().unwrap_or(0);
    let rss_max = rss.iter().copied().max().unwrap_or(0);
    let rss_first = rss.first().copied().unwrap_or(0);
    let rss_last = rss.last().copied().unwrap_or(0);
    let rss_drift = mib(rss_last) - mib(rss_first);
    // Dérive hors chauffe : depuis le premier relevé à 10 s ou plus.
    let rss_after_warmup = samples
        .iter()
        .find(|s| s.at_s >= 9.5)
        .map(|s| s.resident)
        .unwrap_or(rss_first);
    let rss_drift_warm = mib(rss_last) - mib(rss_after_warmup);
    let private_first = samples.first().map(|s| s.private).unwrap_or(0);
    let private_last = samples.last().map(|s| s.private).unwrap_or(0);
    let private_max = samples.iter().map(|s| s.private).max().unwrap_or(0);

    let (width, height) = run.args.resolution.dimensions();
    let os = std::env::consts::OS;
    let mode = format!("{:?}", run.args.mode).to_lowercase();
    let path = format!("{:?}", run.path).to_lowercase();
    println!();
    println!(
        "=== T18 video_view : {os}, {width}x{height}, {} i/s, {mode}, {path} ===",
        run.args.fps
    );
    println!(
        "fin : {reason}, durée {elapsed:.1} s (demandée {} s)",
        run.args.duration
    );
    println!(
        "images produites {produced}, affichées {displayed}, écart {} ({:.2} %)",
        produced as i64 - displayed as i64,
        if produced > 0 {
            (produced as f64 - displayed as f64) / produced as f64 * 100.0
        } else {
            0.0
        }
    );
    println!(
        "  dont remplacées avant prise {overwritten}, remplacées avant dessin {replaced_unrendered} ; échéances manquées par le producteur {late}"
    );
    println!(
        "intervalle entre images affichées : moyenne {mean:.2} ms, p95 {p95:.2} ms, p99 {p99:.2} ms, max {max:.2} ms, > 2× la cible {over_2x}"
    );
    println!("images par seconde réelles : {fps_real:.2}");
    println!(
        "processeur : {} s sur {elapsed:.1} s = {} % d'un cœur",
        text_opt(cpu),
        text_opt(cpu_pct)
    );
    println!(
        "  dont fil producteur {} % (génération de la mire seule {} %) ; processus hors mire {} %",
        text_opt(producer_pct),
        text_opt(generation_pct),
        text_opt(without_generation_pct)
    );
    println!(
        "mémoire résidente ({} relevés à 0 s puis toutes les 10 s, {memory_failures} échecs) : min {:.1} Mio, max {:.1} Mio, première {:.1}, dernière {:.1}, dérive {:+.1} Mio (depuis 10 s : {rss_drift_warm:+.1}), amplitude {:.1} Mio",
        samples.len(),
        mib(rss_min),
        mib(rss_max),
        mib(rss_first),
        mib(rss_last),
        rss_drift,
        mib(rss_max - rss_min)
    );
    println!(
        "mémoire privée : première {:.1} Mio, dernière {:.1} Mio, max {:.1} Mio",
        mib(private_first),
        mib(private_last),
        mib(private_max)
    );

    let rss_series: Vec<String> = samples
        .iter()
        .map(|s| {
            format!(
                "[{:.0},{:.1},{:.1}]",
                s.at_s,
                mib(s.resident),
                mib(s.private)
            )
        })
        .collect();
    let json = format!(
        concat!(
            "{{\"os\":\"{}\",\"width\":{},\"height\":{},\"fps_target\":{},\"mode\":\"{}\",\"path\":\"{}\",",
            "\"end\":\"{}\",\"duration_s\":{:.1},\"produced\":{},\"displayed\":{},\"overwritten\":{},",
            "\"replaced_unrendered\":{},\"producer_late\":{},\"interval_mean_ms\":{:.2},\"interval_p95_ms\":{:.2},",
            "\"interval_p99_ms\":{:.2},\"interval_max_ms\":{:.2},\"intervals_over_2x\":{},\"fps_real\":{:.2},",
            "\"cpu_s\":{},\"cpu_pct_one_core\":{},\"producer_cpu_pct\":{},\"generation_cpu_pct\":{},\"cpu_pct_without_generation\":{},\"rss_min_mib\":{:.1},\"rss_max_mib\":{:.1},",
            "\"rss_drift_mib\":{:.1},\"rss_drift_after_10s_mib\":{:.1},\"rss_range_mib\":{:.1},\"memory_failures\":{},\"memory_samples_s_rss_private_mib\":[{}]}}"
        ),
        os,
        width,
        height,
        run.args.fps,
        mode,
        path,
        reason,
        elapsed,
        produced,
        displayed,
        overwritten,
        replaced_unrendered,
        late,
        mean,
        p95,
        p99,
        max,
        over_2x,
        fps_real,
        json_opt(cpu),
        json_opt(cpu_pct),
        json_opt(producer_pct),
        json_opt(generation_pct),
        json_opt(without_generation_pct),
        mib(rss_min),
        mib(rss_max),
        rss_drift,
        rss_drift_warm,
        mib(rss_max - rss_min),
        memory_failures,
        rss_series.join(",")
    );
    println!("T18_JSON {json}");
    if let Some(out) = &run.args.out {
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
    drop(run);
    cx.quit();
}

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let path = args.path.unwrap_or_else(default_path);
    if path == RenderPath::Surface && !cfg!(target_os = "macos") {
        anyhow::bail!("--path surface n'existe que sur macOS");
    }
    Application::new().run(move |cx| {
        if let Err(error) = start(args, path, cx) {
            eprintln!("démarrage : {error:#}");
            cx.quit();
        }
    });
    Ok(())
}

fn start(args: Args, path: RenderPath, cx: &mut App) -> anyhow::Result<()> {
    let shared = Arc::new(Shared {
        mailbox: Mutex::new(None),
        produced: AtomicU64::new(0),
        overwritten: AtomicU64::new(0),
        late: AtomicU64::new(0),
        generation_cpu_us: AtomicU64::new(0),
        producer_cpu_us: AtomicU64::new(0),
        thread_cpu_failed: AtomicBool::new(false),
        stop: AtomicBool::new(false),
    });
    let run = Arc::new(Mutex::new(Run {
        args: args.clone(),
        path,
        shared: shared.clone(),
        started: Instant::now(),
        cpu_start: process_cpu_time(),
        memory: Arc::new(Mutex::new(Vec::new())),
        video: None,
        memory_failures: Arc::new(AtomicU64::new(0)),
        finished: false,
    }));
    let on_quit: Arc<dyn Fn(&mut App)> = {
        let run = run.clone();
        Arc::new(move |cx: &mut App| finish(&run, "interrompue", cx))
    };
    let capacity = (args.duration as usize + 5) * args.fps as usize;

    let video_window_options = |bounds| WindowOptions {
        window_bounds: Some(bounds),
        ..WindowOptions::default()
    };
    let video = match args.mode {
        Mode::Window => {
            let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
            open_video_window(
                video_window_options(WindowBounds::Windowed(bounds)),
                capacity,
                &on_quit,
                cx,
            )?
        }
        Mode::Fullscreen => {
            let bounds = Bounds::centered(None, size(px(480.), px(160.)), cx);
            let text = format!(
                "T18 : vidéo en plein écran dans l'autre fenêtre ({} i/s, {} s). Échap ou Q pour arrêter.",
                args.fps, args.duration
            );
            cx.open_window(
                video_window_options(WindowBounds::Windowed(bounds)),
                |_, cx| cx.new(|_| StatusView { text }),
            )?;
            let screen = Bounds::centered(None, size(px(1280.), px(720.)), cx);
            open_video_window(
                video_window_options(WindowBounds::Fullscreen(screen)),
                capacity,
                &on_quit,
                cx,
            )?
        }
    };

    {
        let on_quit = on_quit.clone();
        cx.on_window_closed(move |cx| on_quit(cx)).detach();
    }
    // Lancé depuis un terminal : sans activation, la fenêtre peut rester
    // derrière et n'être jamais dessinée.
    cx.activate(true);

    // Début de la mesure : fenêtres ouvertes, producteur pas encore lancé.
    let memory = {
        let mut run = run
            .lock()
            .map_err(|_| anyhow::anyhow!("verrou empoisonné"))?;
        run.video = Some(video.clone());
        run.started = Instant::now();
        run.cpu_start = process_cpu_time();
        run.memory.clone()
    };

    let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
    spawn_producer(&args, path, shared.clone(), wake_tx)?;

    // Réveil de l'interface à chaque image produite.
    cx.spawn({
        let video = video.clone();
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

    // Mémoire relevée toutes les 10 s.
    let memory_failures = Arc::new(AtomicU64::new(0));
    if let Ok(mut run) = run.lock() {
        run.memory_failures = memory_failures.clone();
    }
    cx.spawn({
        let started = Instant::now();
        async move |_cx: &mut AsyncApp| {
            // Premier relevé à 0 s, puis toutes les 10 s.
            loop {
                match memory_sample(started.elapsed().as_secs_f64()) {
                    Some(sample) => {
                        if let Ok(mut samples) = memory.lock() {
                            samples.push(sample);
                        }
                    }
                    None => {
                        memory_failures.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Timer::after(Duration::from_secs(10)).await;
            }
        }
    })
    .detach();

    // Fin de la mesure.
    let duration = Duration::from_secs(args.duration);
    cx.spawn(async move |cx: &mut AsyncApp| {
        Timer::after(duration).await;
        let _ = cx.update(|cx| finish(&run, "durée écoulée", cx));
    })
    .detach();
    Ok(())
}

fn open_video_window(
    options: WindowOptions,
    capacity: usize,
    on_quit: &Arc<dyn Fn(&mut App)>,
    cx: &mut App,
) -> anyhow::Result<Entity<VideoView>> {
    let on_quit = on_quit.clone();
    let handle = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let view = VideoView::new(capacity, on_quit, cx);
            view.focus.focus(window);
            view
        })
    })?;
    handle
        .entity(cx)
        .map_err(|error| anyhow::anyhow!("fenêtre vidéo : {error}"))
}
