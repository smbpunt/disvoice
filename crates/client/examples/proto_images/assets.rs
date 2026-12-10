//! Test images, written once under `$TMPDIR/t75-assets`, and the decode
//! benchmark (no window).

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Instant;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder as _, ImageFormat, RgbImage, RgbaImage};

pub const THREAD_LEN: usize = 200;
pub const GIF_COUNT: usize = 10;
pub const GIF_W: u16 = 400;
pub const GIF_H: u16 = 300;
pub const GIF_FRAMES: usize = 100;

pub fn root() -> PathBuf {
    std::env::temp_dir().join("t75-assets")
}

/// Thumbnail dimensions for message `i`, longest side `side`.
pub fn thumb_dims(i: usize, side: u32) -> (u32, u32) {
    let (w, h) = [(4, 3), (3, 4), (1, 1), (16, 9)][i % 4];
    if w >= h {
        (side, side * h / w)
    } else {
        (side * w / h, side)
    }
}

/// Thumbnail path: even messages JPEG, odd PNG (or all one format).
pub fn thumb_path(i: usize, side: u32, format: &str) -> PathBuf {
    let ext = match format {
        "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => {
            if i % 2 == 0 {
                "jpg"
            } else {
                "png"
            }
        }
    };
    root()
        .join(format!("thumb{side}"))
        .join(format!("{i}.{ext}"))
}

pub fn big_path() -> PathBuf {
    root().join("big-2560.jpg")
}

pub fn gif_path(k: usize) -> PathBuf {
    root().join("gif").join(format!("{k}.gif"))
}

/// Still shown in the thread: `T75_STILL_SIDE=240` uses a 240 px copy,
/// written on first use.
pub fn gif_still_shown(k: usize) -> PathBuf {
    let Ok(side) = std::env::var("T75_STILL_SIDE") else {
        return gif_still_path(k);
    };
    let path = root().join("gif").join(format!("{k}-still-{side}.png"));
    if !path.exists()
        && let Ok(img) = image::open(gif_still_path(k))
        && let Ok(side) = side.parse::<u32>()
    {
        let _ = img
            .resize(side, side, image::imageops::FilterType::Triangle)
            .save(&path);
    }
    path
}

pub fn gif_still_path(k: usize) -> PathBuf {
    root().join("gif").join(format!("{k}-still.png"))
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Photo-like content: gradients, a few soft discs, grain.
fn photo(w: u32, h: u32, seed: u64) -> RgbImage {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let discs: Vec<(f32, f32, f32, [f32; 3])> = (0..6)
        .map(|_| {
            let x = (rng.next() % w as u64) as f32;
            let y = (rng.next() % h as u64) as f32;
            let r = 20.0 + (rng.next() % (w as u64 / 3)) as f32;
            let c = [
                (rng.next() % 255) as f32,
                (rng.next() % 255) as f32,
                (rng.next() % 255) as f32,
            ];
            (x, y, r, c)
        })
        .collect();
    let base = (seed % 7) as f32 * 30.0;
    RgbImage::from_fn(w, h, |x, y| {
        let fx = x as f32 / w as f32;
        let fy = y as f32 / h as f32;
        let mut c = [
            base + 120.0 * fx,
            60.0 + 140.0 * fy,
            200.0 - 100.0 * (fx * 6.0 + fy * 3.0).sin().abs(),
        ];
        for (dx, dy, r, dc) in &discs {
            let d = ((x as f32 - dx).powi(2) + (y as f32 - dy).powi(2)).sqrt();
            let a = (1.0 - d / r).clamp(0.0, 1.0);
            for k in 0..3 {
                c[k] = c[k] * (1.0 - a) + dc[k] * a;
            }
        }
        let n = (rng.next() % 17) as f32 - 8.0;
        image::Rgb([
            (c[0] + n).clamp(0.0, 255.0) as u8,
            (c[1] + n).clamp(0.0, 255.0) as u8,
            (c[2] + n).clamp(0.0, 255.0) as u8,
        ])
    })
}

fn write(path: &Path, img: &RgbImage, format: ImageFormat) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match format {
        ImageFormat::Jpeg => {
            let mut out = std::fs::File::create(path)?;
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(img)?;
        }
        _ => img.save_with_format(path, format)?,
    }
    Ok(())
}

pub fn generate() -> anyhow::Result<()> {
    let t0 = Instant::now();
    for side in [400u32, 320, 240] {
        for i in 0..THREAD_LEN {
            let (w, h) = thumb_dims(i, side);
            let img = photo(w, h, i as u64 + 1);
            for (fmt, format) in [
                ("jpeg", ImageFormat::Jpeg),
                ("png", ImageFormat::Png),
                ("webp", ImageFormat::WebP),
            ] {
                write(&thumb_path(i, side, fmt), &img, format)?;
            }
        }
    }
    let big = photo(2560, 1600, 4242);
    write(&big_path(), &big, ImageFormat::Jpeg)?;
    for k in 0..GIF_COUNT {
        write_gif(k)?;
    }
    println!(
        "gen ok in {:.1} s, under {}",
        t0.elapsed().as_secs_f64(),
        root().display()
    );
    Ok(())
}

/// 400x300, 100 full frames, 40 ms each, looping; first frame as still PNG.
fn write_gif(k: usize) -> anyhow::Result<()> {
    let path = gif_path(k);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut palette = Vec::with_capacity(768);
    for i in 0..256u32 {
        let t = i as f32 / 255.0;
        palette.push((255.0 * t) as u8);
        palette.push((128.0 + 127.0 * (t * 6.28 + k as f32).sin()) as u8);
        palette.push((255.0 * (1.0 - t)) as u8);
    }
    let file = std::fs::File::create(&path)?;
    let mut enc = gif::Encoder::new(file, GIF_W, GIF_H, &palette)?;
    enc.set_repeat(gif::Repeat::Infinite)?;
    let (w, h) = (GIF_W as usize, GIF_H as usize);
    let mut first: Option<Vec<u8>> = None;
    for t in 0..GIF_FRAMES {
        let cx = (t * 4 + k * 37) % w;
        let cy = h / 2 + ((t as f32 / 8.0).sin() * 80.0) as usize - 40;
        let mut buf = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let d2 = (x as i64 - cx as i64).pow(2) + (y as i64 - cy as i64).pow(2);
                buf[y * w + x] = if d2 < 50 * 50 {
                    255 - (t as u8)
                } else {
                    (((x + t * 3) ^ (y + k * 13)) & 0xFF) as u8
                };
            }
        }
        if first.is_none() {
            first = Some(buf.clone());
        }
        let frame = gif::Frame {
            width: GIF_W,
            height: GIF_H,
            delay: 4,
            buffer: std::borrow::Cow::Owned(buf),
            ..gif::Frame::default()
        };
        enc.write_frame(&frame)?;
    }
    if let Some(idx) = first {
        let still = RgbImage::from_fn(GIF_W as u32, GIF_H as u32, |x, y| {
            let i = idx[y as usize * w + x as usize] as usize;
            image::Rgb([palette[i * 3], palette[i * 3 + 1], palette[i * 3 + 2]])
        });
        still.save_with_format(gif_still_path(k), ImageFormat::Png)?;
    }
    Ok(())
}

/// Same steps as GPUI's loader: decode, RGBA8, swap to BGRA.
pub fn decode_still(bytes: &[u8]) -> anyhow::Result<RgbaImage> {
    let format = image::guess_format(bytes)?;
    let mut data = image::load_from_memory_with_format(bytes, format)?.into_rgba8();
    for p in data.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Ok(data)
}

pub fn decode_gif_all(bytes: &[u8]) -> anyhow::Result<Vec<image::Frame>> {
    let decoder = GifDecoder::new(Cursor::new(bytes))?;
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let mut frame = frame?;
        for p in frame.buffer_mut().chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        frames.push(frame);
    }
    Ok(frames)
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((p / 100.0) * (v.len() - 1) as f64).round() as usize]
}

/// Decode cost per format, on the 200 thumbnails of each size.
/// Malloc retention with a sliding window of 10 live thumbnails.
pub fn malloc_window(cross_thread: bool) {
    let m0 = crate::mem::footprint();
    let mut live = std::collections::VecDeque::new();
    for i in 0..THREAD_LEN {
        let Ok(b) = std::fs::read(thumb_path(i, 400, "mixed")) else {
            continue;
        };
        let img = if cross_thread {
            std::thread::spawn(move || decode_still(&b).ok())
                .join()
                .ok()
                .flatten()
        } else {
            decode_still(&b).ok()
        };
        live.push_back(img);
        if live.len() > 10 {
            live.pop_front();
        }
    }
    let m1 = crate::mem::footprint();
    drop(live);
    let m2 = crate::mem::footprint();
    crate::mem::relief();
    println!(
        "malloc fenetre_de_10 inter_fils={cross_thread} depart={:.1}Mo fin={:.1}Mo liberees={:.1}Mo relief={:.1}Mo",
        crate::mem::mb(m0),
        crate::mem::mb(m1),
        crate::mem::mb(m2),
        crate::mem::mb(crate::mem::footprint())
    );
}

pub fn decode_bench() -> anyhow::Result<()> {
    if std::env::var("T75_MALLOC").as_deref() == Ok("same") {
        malloc_window(false);
        return Ok(());
    }
    if std::env::var("T75_MALLOC").as_deref() == Ok("big") {
        let m0 = crate::mem::footprint();
        let b = std::fs::read(big_path())?;
        let img = decode_still(&b)?;
        let m1 = crate::mem::footprint();
        drop(img);
        let m2 = crate::mem::footprint();
        let r = crate::mem::relief();
        let m3 = crate::mem::footprint();
        let v = vec![1u8; 40 << 20];
        let m4 = crate::mem::footprint();
        drop(v);
        let m5 = crate::mem::footprint();
        println!(
            "malloc grande depart={:.1} decodee={:.1} liberee={:.1} relief={:.1}Mo(rendu {:.1}) vec40={:.1} libere={:.1}",
            crate::mem::mb(m0),
            crate::mem::mb(m1),
            crate::mem::mb(m2),
            crate::mem::mb(m3),
            crate::mem::mb(r as u64),
            crate::mem::mb(m4),
            crate::mem::mb(m5)
        );
        return Ok(());
    }
    if std::env::var("T75_MALLOC").as_deref() == Ok("pool") {
        // 8 persistent workers decode; main keeps 4 alive and frees.
        let m0 = crate::mem::footprint();
        let (tx, rx) = std::sync::mpsc::channel::<RgbaImage>();
        let next = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let tx = tx.clone();
            let next = next.clone();
            handles.push(std::thread::spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= THREAD_LEN {
                        break;
                    }
                    if let Ok(b) = std::fs::read(thumb_path(i, 400, "mixed"))
                        && let Ok(img) = decode_still(&b)
                    {
                        let _ = tx.send(img);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            }));
        }
        drop(tx);
        let mut live = std::collections::VecDeque::new();
        for img in rx {
            live.push_back(img);
            if live.len() > 4 {
                live.pop_front();
            }
        }
        let m1 = crate::mem::footprint();
        drop(live);
        crate::mem::relief();
        println!(
            "malloc pool8 fenetre_de_4 depart={:.1}Mo fin={:.1}Mo apres={:.1}Mo",
            crate::mem::mb(m0),
            crate::mem::mb(m1),
            crate::mem::mb(crate::mem::footprint())
        );
        return Ok(());
    }
    if std::env::var("T75_MALLOC").as_deref() == Ok("cross") {
        malloc_window(true);
        return Ok(());
    }
    let m0 = crate::mem::footprint();
    // Malloc behaviour: 200 thumbnails decoded and kept, then freed, on a
    // second thread (as the background executor does).
    let held: Vec<RgbaImage> = std::thread::spawn(|| {
        (0..THREAD_LEN)
            .filter_map(|i| std::fs::read(thumb_path(i, 400, "mixed")).ok())
            .filter_map(|b| decode_still(&b).ok())
            .collect()
    })
    .join()
    .unwrap_or_default();
    let m1 = crate::mem::footprint();
    drop(held);
    let m2 = crate::mem::footprint();
    let released = crate::mem::relief();
    let m3 = crate::mem::footprint();
    println!(
        "malloc depart={:.1}Mo 200_decodees={:.1}Mo liberees={:.1}Mo apres_relief={:.1}Mo (relief={:.1}Mo)",
        crate::mem::mb(m0),
        crate::mem::mb(m1),
        crate::mem::mb(m2),
        crate::mem::mb(m3),
        crate::mem::mb(released as u64)
    );
    for side in [400u32, 320, 240] {
        for fmt in ["jpeg", "png", "webp"] {
            let files: Vec<Vec<u8>> = (0..THREAD_LEN)
                .map(|i| std::fs::read(thumb_path(i, side, fmt)))
                .collect::<Result<_, _>>()?;
            let encoded: usize = files.iter().map(Vec::len).sum();
            // Warm-up pass, then the measured one.
            for f in &files {
                decode_still(f)?;
            }
            let mut times = Vec::new();
            let mut decoded = 0usize;
            for f in &files {
                let t = Instant::now();
                let img = decode_still(f)?;
                times.push(t.elapsed().as_secs_f64() * 1000.0);
                decoded += img.len();
            }
            let total: f64 = times.iter().sum();
            println!(
                "decode side={side} fmt={fmt} encoded_total={:.1}Mo encoded_avg={:.1}Ko decoded_bgra_total={:.1}Mo decoded_avg={:.1}Ko ms_avg={:.3} ms_p95={:.3}",
                encoded as f64 / 1048576.0,
                encoded as f64 / 1024.0 / THREAD_LEN as f64,
                decoded as f64 / 1048576.0,
                decoded as f64 / 1024.0 / THREAD_LEN as f64,
                total / THREAD_LEN as f64,
                pct(&mut times, 95.0)
            );
        }
    }
    let bytes = std::fs::read(gif_path(0))?;
    let t = Instant::now();
    let frames = decode_gif_all(&bytes)?;
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let decoded: usize = frames.iter().map(|f| f.buffer().len()).sum();
    println!(
        "decode gif file={:.1}Ko frames={} decoded_bgra_total={:.1}Mo ms_total={ms:.1} ms_per_frame={:.3}",
        bytes.len() as f64 / 1024.0,
        frames.len(),
        decoded as f64 / 1048576.0,
        ms / frames.len() as f64
    );
    let big = std::fs::read(big_path())?;
    let t = Instant::now();
    let img = decode_still(&big)?;
    println!(
        "decode big file={:.1}Ko {}x{} decoded_bgra={:.1}Mo ms={:.1}",
        big.len() as f64 / 1024.0,
        img.width(),
        img.height(),
        img.len() as f64 / 1048576.0,
        t.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}
