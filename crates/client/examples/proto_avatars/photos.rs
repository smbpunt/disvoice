//! The data of the prototype, made in memory at launch: 50 members with
//! a 256 px photo (JPEG for even members, PNG with a transparent
//! background for odd ones, as F298 prepares them), and a thread of 200
//! messages. Everything is deterministic (a small linear congruential
//! generator, no dependency).

use std::io::Cursor;
use std::sync::Arc;
use std::time::Instant;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ImageFormat, Rgba, RgbaImage};

pub const MEMBERS: usize = 50;
pub const MESSAGES: usize = 200;
pub const PHOTO_SIDE: u32 = 256;

const FIRST: [&str; 25] = [
    "Alice", "Bruno", "Chloé", "David", "Emma", "Farid", "Gaëlle", "Hugo", "Inès", "Jules",
    "Karim", "Léa", "Marc", "Nina", "Oscar", "Paul", "Quentin", "Rose", "Samir", "Théo", "Ugo",
    "Vera", "Willy", "Yanis", "Zoé",
];
const LAST: [&str; 10] = [
    "Martin", "Bernard", "Dubois", "Petit", "Durand", "Leroy", "Moreau", "Simon", "Laurent", "Roux",
];
const WORDS: [&str; 24] = [
    "on", "se", "retrouve", "ce", "soir", "pour", "la", "partie", "le", "serveur", "marche",
    "bien", "depuis", "hier", "tu", "as", "vu", "le", "nouveau", "salon", "vocal", "merci", "à",
    "tous",
];

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

pub struct Member {
    pub name: String,
    pub initials: String,
    /// Hue of the initials circle.
    pub tint: u32,
    /// The photo as received: 256 px, JPEG or PNG.
    pub photo: Arc<[u8]>,
    /// The same photo decoded and reduced to `side` px, re-encoded as
    /// PNG (fallback 1), when asked.
    pub small: Option<Arc<[u8]>>,
}

pub struct Message {
    pub author: usize,
    pub text: String,
    /// Same author as the message before it.
    pub follows: bool,
}

pub struct Data {
    pub members: Vec<Member>,
    pub messages: Vec<Message>,
}

const TINTS: [u32; 8] = [
    0x5B7FD6, 0xD6705B, 0x4FA67A, 0xB25BD6, 0xD6A84F, 0x4FA6B2, 0xD65B8E, 0x7A8A4F,
];

/// Makes the members, their photos and the thread. `small` reduces each
/// photo to that side before it is given to the cache (fallback 1).
pub fn make(small: Option<u32>) -> anyhow::Result<Data> {
    let started = Instant::now();
    let mut rng = Rng::new(7);
    let mut members = Vec::with_capacity(MEMBERS);
    let (mut jpeg_bytes, mut png_bytes) = (0, 0);
    for i in 0..MEMBERS {
        let first = FIRST[i % FIRST.len()];
        let last = LAST[(i * 7 + i / FIRST.len()) % LAST.len()];
        let photo = photo(i, &mut rng)?;
        if i % 2 == 0 {
            jpeg_bytes += photo.len();
        } else {
            png_bytes += photo.len();
        }
        members.push(Member {
            name: format!("{first} {last}"),
            initials: format!(
                "{}{}",
                first.chars().next().unwrap_or('?'),
                last.chars().next().unwrap_or('?')
            ),
            tint: TINTS[i % TINTS.len()],
            photo: Arc::from(photo),
            small: None,
        });
    }
    println!(
        "photos {MEMBERS} de {PHOTO_SIDE} px : JPEG {} Kio en tout, PNG {} Kio en tout, faites en {:.0} ms",
        jpeg_bytes / 1024,
        png_bytes / 1024,
        started.elapsed().as_secs_f64() * 1000.0
    );
    if let Some(side) = small {
        let started = Instant::now();
        let mut total = 0;
        for member in &mut members {
            let reduced = reduce(&member.photo, side)?;
            total += reduced.len();
            member.small = Some(Arc::from(reduced));
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "repli 1 : {MEMBERS} photos décodées et réduites à {side} px en {ms:.0} ms ({:.2} ms par photo), {} Kio en PNG",
            ms / MEMBERS as f64,
            total / 1024
        );
    }
    let mut messages = Vec::with_capacity(MESSAGES);
    let mut previous = None;
    for _ in 0..MESSAGES {
        // About four messages in ten follow one of the same author.
        let author = match previous {
            Some(author) if rng.below(10) < 4 => author,
            _ => rng.below(MEMBERS),
        };
        let words = 4 + rng.below(36);
        let text = (0..words)
            .map(|_| WORDS[rng.below(WORDS.len())])
            .collect::<Vec<_>>()
            .join(" ");
        messages.push(Message {
            author,
            text,
            follows: previous == Some(author),
        });
        previous = Some(author);
    }
    Ok(Data { members, messages })
}

/// A photo-like picture: a gradient background, a head and shoulders,
/// and grain (so JPEG and PNG weigh what real photos do).
fn photo(index: usize, rng: &mut Rng) -> anyhow::Result<Vec<u8>> {
    let side = PHOTO_SIDE;
    let tint = TINTS[index % TINTS.len()];
    let (r0, g0, b0) = (
        (tint >> 16) as f32,
        ((tint >> 8) & 0xFF) as f32,
        (tint & 0xFF) as f32,
    );
    let transparent = index % 2 == 1;
    let skin = [
        [233.0, 196.0, 160.0],
        [198.0, 140.0, 100.0],
        [141.0, 95.0, 66.0],
    ][index % 3];
    let mut picture = RgbaImage::new(side, side);
    let c = side as f32 / 2.0;
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32, y as f32);
        let grain = (rng.below(25) as f32) - 12.0;
        let head = ((fx - c) / 52.0).powi(2) + ((fy - 100.0) / 62.0).powi(2) < 1.0;
        let body = ((fx - c) / 100.0).powi(2) + ((fy - 250.0) / 80.0).powi(2) < 1.0;
        let (rgb, alpha) = if head {
            (skin, 255.0)
        } else if body {
            ([r0 * 0.6, g0 * 0.6, b0 * 0.6], 255.0)
        } else {
            let t = fy / side as f32;
            let back = [
                r0 * (1.0 - t) + 240.0 * t,
                g0 * (1.0 - t) + 230.0 * t,
                b0 * (1.0 - t) + 220.0 * t,
            ];
            (back, if transparent { 0.0 } else { 255.0 })
        };
        let channel = |v: f32| (v + grain).clamp(0.0, 255.0) as u8;
        *pixel = Rgba([
            channel(rgb[0]),
            channel(rgb[1]),
            channel(rgb[2]),
            alpha as u8,
        ]);
    }
    let mut bytes = Cursor::new(Vec::new());
    if transparent {
        picture.write_to(&mut bytes, ImageFormat::Png)?;
    } else {
        let rgb = image::DynamicImage::ImageRgba8(picture).into_rgb8();
        JpegEncoder::new_with_quality(&mut bytes, 85).encode_image(&rgb)?;
    }
    Ok(bytes.into_inner())
}

/// Fallback 1: the photo decoded, reduced to `side` px, and given to the
/// cache as a PNG of that side.
fn reduce(bytes: &[u8], side: u32) -> anyhow::Result<Vec<u8>> {
    let decoded = image::load_from_memory(bytes)?.into_rgba8();
    let reduced = image::imageops::resize(&decoded, side, side, FilterType::CatmullRom);
    let mut out = Cursor::new(Vec::new());
    reduced.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}
