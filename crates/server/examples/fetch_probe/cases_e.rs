//! Measure (e): pictures.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use crate::alloc;
use crate::picture::{self, Refused};

const MAX_ALLOC: u64 = 512 * 1024 * 1024;

fn fixtures() -> String {
    std::env::var("FIXTURES")
        .unwrap_or_else(|_| "/private/tmp/claude-501/s/949203102230/scratchpad/fx".into())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn encode(img: &DynamicImage, fmt: ImageFormat) -> Vec<u8> {
    let mut v = Cursor::new(Vec::new());
    img.write_to(&mut v, fmt).unwrap();
    v.into_inner()
}

fn small_gif(w: u16, h: u16) -> Vec<u8> {
    let mut v = Vec::new();
    {
        let palette: Vec<u8> = (0..=255u8).flat_map(|i| [i, 255 - i, i / 2]).collect();
        let mut e = gif::Encoder::new(&mut v, w, h, &palette).unwrap();
        let pixels: Vec<u8> = (0..u32::from(w) * u32::from(h))
            .map(|i| (i * 7 % 256) as u8)
            .collect();
        let f = gif::Frame::from_indexed_pixels(w, h, pixels, None);
        e.write_frame(&f).unwrap();
    }
    v
}

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    let mut rgba = RgbaImage::new(128, 96);
    for (x, y, p) in rgba.enumerate_pixels_mut() {
        *p = image::Rgba([
            (x * 2) as u8,
            (y * 2) as u8,
            (x ^ y) as u8,
            if x < 10 { 100 } else { 255 },
        ]);
    }
    let rgba = DynamicImage::ImageRgba8(rgba);
    let rgb = DynamicImage::ImageRgb8(rgba.to_rgb8());
    vec![
        ("png", encode(&rgba, ImageFormat::Png)),
        ("jpeg", encode(&rgb, ImageFormat::Jpeg)),
        ("webp", encode(&rgba, ImageFormat::WebP)),
        ("gif", small_gif(128, 96)),
    ]
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = (data.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    v.extend_from_slice(&crc.sum().to_be_bytes());
    v
}

/// PNG with its IHDR rewritten (sides, depth, colour type), data left as is.
fn png_patched(png: &[u8], w: u32, h: u32, depth: u8, color: u8) -> Vec<u8> {
    let mut ihdr = png[16..29].to_vec();
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = depth;
    ihdr[9] = color;
    let mut v = png[..8].to_vec();
    v.extend(png_chunk(b"IHDR", &ihdr));
    v.extend_from_slice(&png[33..]);
    v
}

fn jpeg_patched(jpeg: &[u8], w: u16, h: u16) -> Vec<u8> {
    let mut v = jpeg.to_vec();
    let mut i = 2;
    while i + 9 < v.len() {
        if v[i] == 0xFF && matches!(v[i + 1], 0xC0 | 0xC1 | 0xC2) {
            v[i + 5..i + 7].copy_from_slice(&h.to_be_bytes());
            v[i + 7..i + 9].copy_from_slice(&w.to_be_bytes());
            return v;
        }
        let len = u16::from_be_bytes([v[i + 2], v[i + 3]]) as usize;
        i += 2 + len;
    }
    v
}

fn gif_patched(g: &[u8], w: u16, h: u16) -> Vec<u8> {
    let mut v = g.to_vec();
    v[6..8].copy_from_slice(&w.to_le_bytes());
    v[8..10].copy_from_slice(&h.to_le_bytes());
    // Image descriptor right after the global palette (768 bytes).
    let d = 13 + 768;
    if v[d] == 0x2C {
        v[d + 5..d + 7].copy_from_slice(&w.to_le_bytes());
        v[d + 7..d + 9].copy_from_slice(&h.to_le_bytes());
    }
    v
}

/// VP8X canvas of `w`×`h` around the chunks of a small lossless WebP.
fn webp_patched(webp: &[u8], w: u32, h: u32) -> Vec<u8> {
    let inner = &webp[12..];
    let mut x = vec![0x10u8, 0, 0, 0];
    x.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    x.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    let mut body = b"WEBP".to_vec();
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&x);
    body.extend_from_slice(inner);
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend(body);
    v
}

fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, ()> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| ())
}

fn exif_jpeg() -> Vec<u8> {
    let mut img = RgbImage::new(64, 32);
    for (x, _, p) in img.enumerate_pixels_mut() {
        *p = image::Rgb([(x * 4) as u8, 0, 0]);
    }
    let jpeg = encode(&DynamicImage::ImageRgb8(img), ImageFormat::Jpeg);
    // TIFF, big endian: IFD0 { Orientation = 6, GPS IFD pointer }, GPS IFD { LatitudeRef = "N" }.
    let mut t = b"MM\0\x2a\0\0\0\x08".to_vec();
    t.extend_from_slice(&2u16.to_be_bytes());
    t.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
    t.extend_from_slice(&[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
    t.extend_from_slice(&0u32.to_be_bytes());
    t.extend_from_slice(&1u16.to_be_bytes());
    t.extend_from_slice(&[0x00, 0x01, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0]);
    t.extend_from_slice(&0u32.to_be_bytes());
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(t);
    let mut v = jpeg[..2].to_vec();
    v.extend_from_slice(&[0xFF, 0xE1]);
    v.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    v.extend(app1);
    let com = b"SECRET-COMMENT GPS 48.85,2.35";
    v.extend_from_slice(&[0xFF, 0xFE]);
    v.extend_from_slice(&((com.len() + 2) as u16).to_be_bytes());
    v.extend_from_slice(com);
    v.extend_from_slice(&jpeg[2..]);
    v
}

fn contains(h: &[u8], n: &[u8]) -> bool {
    h.windows(n.len()).any(|w| w == n)
}

pub fn run() {
    println!("== (e) pictures");
    std::panic::set_hook(Box::new(|_| {}));
    let samples = samples();
    // 1. 30,000 x 30,000 headers, a few bytes.
    let png = &samples[0].1;
    let jpeg = &samples[1].1;
    let gif = &samples[3].1;
    let small_lossless = encode(
        &DynamicImage::ImageRgba8(RgbaImage::new(8, 8)),
        ImageFormat::WebP,
    );
    let huge = [
        ("png 30000x30000", png_patched(png, 30000, 30000, 8, 6)),
        ("jpeg 30000x30000", jpeg_patched(jpeg, 30000, 30000)),
        (
            "webp 30000x30000 (VP8X)",
            webp_patched(&small_lossless, 30000, 30000),
        ),
        ("gif 30000x30000", gif_patched(gif, 30000, 30000)),
        ("jpeg 4001x4000", jpeg_patched(jpeg, 4001, 4000)),
        (
            "png 4000x4000 16 bits RGBA",
            png_patched(png, 4000, 4000, 16, 6),
        ),
        (
            "png announces 100x100, bigger data",
            png_patched(png, 100, 100, 8, 6),
        ),
    ];
    for (name, bytes) in &huge {
        let base = alloc::start();
        let t = Instant::now();
        let r = guarded(|| picture::thumbnail(bytes, MAX_ALLOC).map(|o| (o.width, o.height)));
        let el = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "  {name} ({} bytes): {:?} in {el:.3} ms, peak +{}",
            bytes.len(),
            r,
            alloc::mib(alloc::peak_since(base))
        );
    }
    // 2. At the cap.
    let dir = fixtures();
    let runs: Vec<(&str, u64)> = [
        "prog.jpg",
        "cmyk_prog.jpg",
        "base.jpg",
        "photo_prog.jpg",
        "inter.png",
        "lossless.webp",
        "lossless_alpha.webp",
        "big.gif",
        "prog12.jpg",
        "prog8.jpg",
        "inter8.png",
        "lossless_alpha8.webp",
        "big8.gif",
        "cmyk_prog8.jpg",
    ]
    .into_iter()
    .map(|f| (f, MAX_ALLOC))
    .chain([
        ("prog.jpg", 128 << 20),
        ("prog.jpg", 96 << 20),
        ("cmyk_prog.jpg", 128 << 20),
        ("inter.png", 96 << 20),
        ("lossless_alpha.webp", 96 << 20),
        ("base.jpg", 96 << 20),
    ])
    .collect();
    for (file, max_alloc) in runs {
        let Ok(bytes) = std::fs::read(format!("{dir}/{file}")) else {
            println!("  {file}: missing");
            continue;
        };
        let base = alloc::start();
        let cpu = alloc::thread_cpu();
        let t = Instant::now();
        let r = guarded(|| {
            let img = picture::decode(&bytes, max_alloc)?;
            let dec_ms = t.elapsed().as_secs_f64() * 1000.0;
            let thumb = picture::fit(&img, 400, 256 * 1024)?;
            let direct = picture::fit(&img, 1600, 1024 * 1024)?;
            Ok::<_, Refused>((
                dec_ms,
                thumb.bytes.len(),
                thumb.png,
                direct.bytes.len(),
                direct.width,
                direct.height,
            ))
        });
        let cpu = alloc::thread_cpu() - cpu;
        println!(
            "  {file} max_alloc {} MiB ({:.1} MB): {:?}; total {:.0} ms wall, {:.0} ms CPU; peak +{}",
            max_alloc >> 20,
            bytes.len() as f64 / 1e6,
            r,
            t.elapsed().as_secs_f64() * 1000.0,
            cpu.as_secs_f64() * 1000.0,
            alloc::mib(alloc::peak_since(base))
        );
    }
    // 3. 40 corrupt or truncated files.
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let (mut ok, mut err, mut panics) = (0, 0, 0);
    for (name, s) in &samples {
        for k in 0..10 {
            let bytes = if k < 6 {
                s[..s.len() * (k + 2) / 9].to_vec()
            } else {
                let mut v = s.clone();
                let from = 12 + rng.below(40);
                for b in v.iter_mut().skip(from).take(64) {
                    *b = rng.next() as u8;
                }
                v
            };
            match guarded(|| picture::thumbnail(&bytes, MAX_ALLOC)) {
                Ok(Ok(_)) => {
                    ok += 1;
                    println!("    corrupt {name} #{k}: decoded anyway");
                }
                Ok(Err(_)) => err += 1,
                Err(()) => panics += 1,
            }
        }
    }
    println!("  40 corrupt/truncated: {err} errors, {ok} decoded anyway, {panics} panics (caught)");
    // 4. 10,000 mutations.
    let (mut ok, mut err, mut panics) = (0, 0, 0);
    let mut panic_kinds = std::collections::BTreeMap::new();
    let t = Instant::now();
    let mut worst = 0f64;
    for i in 0..10_000 {
        let (name, s) = &samples[i % 4];
        let mut v = s.clone();
        for _ in 0..1 + rng.below(8) {
            let at = rng.below(v.len());
            v[at] = rng.next() as u8;
        }
        if rng.below(10) == 0 {
            v.truncate(rng.below(v.len()) + 1);
        }
        let t1 = Instant::now();
        match guarded(|| picture::thumbnail(&v, MAX_ALLOC)) {
            Ok(Ok(_)) => ok += 1,
            Ok(Err(_)) => err += 1,
            Err(()) => {
                panics += 1;
                *panic_kinds.entry(*name).or_insert(0) += 1;
            }
        }
        worst = worst.max(t1.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "  10,000 mutations: {ok} decoded, {err} errors, {panics} panics caught {panic_kinds:?}; {:.1} s total, worst {worst:.1} ms",
        t.elapsed().as_secs_f64()
    );
    // 5. Metadata.
    let ex = exif_jpeg();
    let r = picture::thumbnail(&ex, MAX_ALLOC).unwrap();
    println!(
        "  JPEG with EXIF (orientation 6, GPS) and comment: out {}x{} {}, Exif={} GPS/comment={} same bytes={}",
        r.width,
        r.height,
        if r.png { "PNG" } else { "JPEG" },
        contains(&r.bytes, b"Exif"),
        contains(&r.bytes, b"SECRET") || contains(&r.bytes, b"GPS"),
        r.bytes == ex
    );
    let mut meta_png = png[..33].to_vec();
    meta_png.extend(png_chunk(b"tEXt", b"Comment\0SECRET-PNG"));
    meta_png.extend(png_chunk(b"eXIf", b"MM\0\x2a\0\0\0\x08\0\0"));
    meta_png.extend_from_slice(&png[33..]);
    meta_png.extend_from_slice(b"<script>alert(1)</script>PK\x03\x04");
    let r = picture::thumbnail(&meta_png, MAX_ALLOC).unwrap();
    println!(
        "  PNG with tEXt, eXIf and a script tail (polyglot): out {} bytes, SECRET={} eXIf={} script={}",
        r.bytes.len(),
        contains(&r.bytes, b"SECRET"),
        contains(&r.bytes, b"eXIf"),
        contains(&r.bytes, b"script")
    );
    // 6. Not pictures.
    for (name, bytes) in [
        (
            "svg",
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"></svg>"[..],
        ),
        ("html", b"<!doctype html><html><title>x</title></html>"),
        ("pdf", b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj"),
        ("bmp", b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0\x28\0"),
        ("ico", b"\0\0\x01\0\x01\0\x10\x10\0\0\x01\0 \0"),
        ("tiff", b"II*\0\x08\0\0\0\0\0\0\0\0\0"),
        ("avif", b"\0\0\0\x1cftypavif\0\0\0\0avifmif1"),
        ("tiny png", b"\x89PNG\r\n\x1a\n\0"),
    ] {
        let t = Instant::now();
        println!(
            "  {name} served as image: {:?} in {:.3} ms",
            picture::thumbnail(bytes, MAX_ALLOC).err(),
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    let _ = std::panic::take_hook();
}
