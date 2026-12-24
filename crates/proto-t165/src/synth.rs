//! Synthetic sources, computed once then looped: a screen of text that
//! scrolls with a moving picture in a corner, and a webcam (a face that
//! moves in front of a soft background, with sensor noise).

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncoderTarget, FrameKind, FrameSize, VideoEncoder, VideoFrame,
};

pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

pub struct Loop {
    pub size: FrameSize,
    pictures: Vec<Vec<u8>>,
}

impl Loop {
    pub fn len(&self) -> usize {
        self.pictures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty()
    }

    /// Picture `index` of the loop, copied as a capture does.
    pub fn frame(&self, index: usize, timestamp: Duration) -> VideoFrame {
        let data = self.pictures[index % self.pictures.len()].clone();
        VideoFrame::new(self.size, ColorRange::Full, timestamp, data).expect("synthetic size")
    }
}

/// Text that scrolls by 4 pixels per picture; the loop has no seam.
pub fn screen(size: FrameSize, pictures: usize) -> Loop {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let step = 4;
    let tile = pictures * step;
    let mut noise = Noise::new(0x51ab);
    let glyphs: Vec<[u8; 16]> = (0..40)
        .map(|_| std::array::from_fn(|row| if (3..13).contains(&row) { (noise.next() >> 9) as u8 & 0x7e } else { 0 }))
        .collect();
    let mut page = vec![246u8; width * tile];
    for line in 0..tile / 20 {
        let length = 20 + noise.next() as usize % (width / 9);
        for column in 0..length.min(width / 9 - 1) {
            if noise.next() % 6 == 0 {
                continue;
            }
            let glyph = &glyphs[noise.next() as usize % glyphs.len()];
            for (row, bits) in glyph.iter().enumerate() {
                for bit in 0..8 {
                    if bits >> bit & 1 == 1 {
                        page[(line * 20 + row) * width + column * 9 + bit] = 40;
                    }
                }
            }
        }
    }
    let (vw, vh) = (width / 4 & !1, height / 4 & !1);
    let pictures = (0..pictures)
        .map(|index| {
            let mut data = Vec::with_capacity(size.nv12_len());
            for row in 0..height {
                let from = (row + index * step) % tile;
                data.extend_from_slice(&page[from * width..][..width]);
            }
            data.resize(size.nv12_len(), 128);
            let phase = index as f32 / pictures as f32 * std::f32::consts::TAU;
            for row in 0..vh {
                let y = row as f32 / vh as f32;
                for column in 0..vw {
                    let x = column as f32 / vw as f32;
                    let wave = (x * 9.0 + phase.sin() * 3.0).sin() * (y * 7.0 + phase.cos() * 2.0).cos();
                    let value = 128.0 + wave * 80.0 + (noise.next() % 9) as f32 - 4.0;
                    data[(height - vh + row) * width + width - vw + column] = value as u8;
                }
            }
            data
        })
        .collect();
    Loop { size, pictures }
}

/// A webcam: played forth and back by the caller's index, seamless because
/// the movement is periodic.
pub fn webcam(size: FrameSize, pictures: usize) -> Loop {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut noise = Noise::new(0x77f1);
    let pictures = (0..pictures)
        .map(|index| {
            let phase = index as f32 / pictures as f32 * std::f32::consts::TAU;
            let (cx, cy) = (0.5 + 0.04 * phase.sin(), 0.48 + 0.02 * (2.0 * phase).sin());
            let inside = |x: f32, y: f32| ((x - cx) / 0.16).powi(2) + ((y - cy) / 0.33).powi(2);
            let mut data = Vec::with_capacity(size.nv12_len());
            for row in 0..height {
                let y = row as f32 / height as f32;
                for column in 0..width {
                    let x = column as f32 / width as f32;
                    let face = inside(x, y);
                    let base = if face < 1.0 {
                        170.0 - 40.0 * face + 12.0 * (x * 60.0).sin() * (y * 50.0).sin()
                    } else {
                        70.0 + 50.0 * x + 20.0 * (y * 14.0).sin() * (x * 11.0).cos()
                    };
                    data.push((base + (noise.next() % 7) as f32 - 3.0) as u8);
                }
            }
            for row in 0..height / 2 {
                let y = row as f32 / (height / 2) as f32;
                for column in 0..width / 2 {
                    let x = column as f32 / (width / 2) as f32;
                    data.extend(if inside(x, y) < 1.0 { [112u8, 154] } else { [134, 122] });
                }
            }
            data
        })
        .collect();
    Loop { size, pictures }
}

/// Encodes `count` pictures at `rate`, the first one alone being a key frame.
pub fn encode_stream(
    encoder: &mut dyn VideoEncoder,
    source: &Loop,
    target: EncoderTarget,
    count: usize,
) -> Vec<Vec<u8>> {
    encoder.set_target(target).expect("target");
    let interval = Duration::from_secs(1) / target.frame_rate;
    let mut out = Vec::new();
    for index in 0..count {
        let wanted = if index == 0 { FrameKind::Key } else { FrameKind::Delta };
        let frame = source.frame(index, interval * index as u32);
        if let Some(encoded) = encoder.encode(&frame, wanted).expect("encoding") {
            out.push(encoded.data().to_vec());
        }
    }
    out
}
