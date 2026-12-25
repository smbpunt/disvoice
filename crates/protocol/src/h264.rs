//! Reading of an H.264 stream (Annex B) without decoding it: its units, the
//! picture size its SPS announces, the start of its slices. Pure functions,
//! made for bytes that nobody vouches for: whatever they receive, they answer
//! `None` or skip, without panic nor reading out of bounds.
//!
//! The server judges the size and the pace of a video with it (F474); the
//! Windows decoder takes from it the true size of a picture (its buffers are
//! aligned to 16 rows, 1088 for 1080p).

mod bits;
mod synthetic;

#[cfg(test)]
mod tests;

pub use bits::{Bits, unescape};
pub use synthetic::{baseline_sps, fake_picture_head};

/// Side of a macroblock: a coded size is a multiple of it.
pub const MACROBLOCK: u32 = 16;

/// Profiles whose SPS carries the chroma format and the bit depth
/// (H.264, 7.3.2.1.1).
const HIGH_PROFILES: [u8; 12] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134];

/// Bytes read of an SPS: a Baseline one takes a few dozen. One that says
/// nothing of its size within that is unreadable.
const MAX_SPS_BYTES: usize = 512;

/// Bytes read of a slice header or of a PPS: their first fields fit
/// comfortably in them.
const MAX_HEADER_BYTES: usize = 16;

/// Largest identifier of an SPS, and of a PPS.
const MAX_SPS_ID: u32 = 31;
const MAX_PPS_ID: u32 = 255;

/// NAL types useful here (H.264, table 7-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NalKind {
    /// Slice of an ordinary frame.
    Slice,
    /// Slice of an IDR frame.
    IdrSlice,
    /// Sequence parameter set.
    Sps,
    /// Picture parameter set.
    Pps,
    /// Access unit delimiter, useless on the network.
    AccessUnitDelimiter,
    /// Unit that carries no picture and that a decoder may ignore (types 6
    /// and 10 to 14: SEI, filler…).
    Ancillary,
    /// Any other type: picture of another profile, or packet of the network
    /// that no encoder writes.
    Other,
}

impl NalKind {
    /// Type of a NAL from its first byte.
    pub fn of(nal: &[u8]) -> Option<Self> {
        Some(match nal.first()? & 0x1f {
            1 => Self::Slice,
            5 => Self::IdrSlice,
            7 => Self::Sps,
            8 => Self::Pps,
            9 => Self::AccessUnitDelimiter,
            6 | 10..=14 => Self::Ancillary,
            _ => Self::Other,
        })
    }
}

/// NALs of an Annex B block (start codes `00 00 01` or `00 00 00 01`),
/// without their start code or the zeros that precede it. What precedes the
/// first code is ignored.
pub fn nal_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut index = 0;
    while let Some(window) = data.get(index..index + 3) {
        // No start code can hold a byte above 1.
        index += match window {
            [0, 0, 1] => {
                starts.push(index + 3);
                3
            }
            [_, _, last] if *last > 1 => 3,
            _ => 1,
        };
    }
    let mut nals = Vec::with_capacity(starts.len());
    for (position, &start) in starts.iter().enumerate() {
        let end = starts.get(position + 1).map_or(data.len(), |next| next - 3);
        let mut nal = data.get(start..end).unwrap_or_default();
        while let [rest @ .., 0] = nal {
            nal = rest;
        }
        if !nal.is_empty() {
            nals.push(nal);
        }
    }
    nals
}

/// What an SPS says of the pictures that refer to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sps {
    /// Its identifier, 0 to 31.
    pub id: u32,
    /// Width and height shown, cropping applied.
    pub shown: (u32, u32),
    /// Width and height coded, before cropping: whole macroblocks.
    pub coded: (u32, u32),
}

impl Sps {
    /// Reads an SPS (whole NAL, header included, without start code). `None`
    /// if it is unreadable or absurd.
    pub fn read(nal: &[u8]) -> Option<Self> {
        let payload = unescape(prefix(nal, MAX_SPS_BYTES)?);
        let profile = *payload.first()?;
        let mut bits = Bits::new(payload.get(3..)?);
        let id = bits.ue().filter(|id| *id <= MAX_SPS_ID)?;
        let chroma = chroma_format(&mut bits, profile)?;
        skip_picture_order(&mut bits)?;
        bits.ue()?;
        bits.bit()?;
        let width = bits.ue()?.checked_add(1)?.checked_mul(MACROBLOCK)?;
        let height_units = bits.ue()?.checked_add(1)?;
        let frame_mbs_only = bits.bit()?;
        if frame_mbs_only == 0 {
            bits.bit()?;
        }
        let field = 2 - frame_mbs_only;
        let height = height_units.checked_mul(MACROBLOCK)?.checked_mul(field)?;
        bits.bit()?;
        let shown = if bits.bit()? == 1 {
            cropped(&mut bits, (width, height), chroma, field)?
        } else {
            (width, height)
        };
        Some(Self {
            id,
            shown,
            coded: (width, height),
        })
    }
}

/// Chroma format, after the fields that only the "high" profiles carry.
/// `None` for an SPS with scaling matrices: the negotiated profile has none.
fn chroma_format(bits: &mut Bits<'_>, profile: u8) -> Option<u32> {
    if !HIGH_PROFILES.contains(&profile) {
        return Some(1);
    }
    let chroma = bits.ue().filter(|chroma| *chroma <= 3)?;
    if chroma == 3 {
        bits.bit()?;
    }
    bits.ue()?;
    bits.ue()?;
    bits.bit()?;
    (bits.bit()? == 0).then_some(chroma)
}

/// Skips `log2_max_frame_num` and the picture order.
fn skip_picture_order(bits: &mut Bits<'_>) -> Option<()> {
    bits.ue()?;
    match bits.ue()? {
        0 => {
            bits.ue()?;
        }
        1 => {
            bits.bit()?;
            bits.ue()?;
            bits.ue()?;
            let cycle = bits.ue().filter(|cycle| *cycle <= 255)?;
            for _ in 0..cycle {
                bits.ue()?;
            }
        }
        2 => {}
        _ => return None,
    }
    Some(())
}

/// Size left by the cropping read here, never empty. Cropping units: H.264,
/// table 6-1 and equations 7-19 to 7-22.
fn cropped(
    bits: &mut Bits<'_>,
    (width, height): (u32, u32),
    chroma: u32,
    field: u32,
) -> Option<(u32, u32)> {
    let (unit_x, unit_y) = match chroma {
        1 => (2, 2 * field),
        2 => (2, field),
        _ => (1, field),
    };
    let (left, right) = (bits.ue()?, bits.ue()?);
    let (top, bottom) = (bits.ue()?, bits.ue()?);
    let width = width.checked_sub(left.checked_add(right)?.checked_mul(unit_x)?)?;
    let height = height.checked_sub(top.checked_add(bottom)?.checked_mul(unit_y)?)?;
    (width > 0 && height > 0).then_some((width, height))
}

/// Which SPS a PPS refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pps {
    /// Its identifier, 0 to 255.
    pub id: u32,
    /// Identifier of its SPS.
    pub sps: u32,
}

impl Pps {
    /// Reads a PPS (whole NAL). `None` if it is unreadable or absurd.
    pub fn read(nal: &[u8]) -> Option<Self> {
        let payload = unescape(prefix(nal, MAX_HEADER_BYTES)?);
        let mut bits = Bits::new(&payload);
        Some(Self {
            id: bits.ue().filter(|id| *id <= MAX_PPS_ID)?,
            sps: bits.ue().filter(|id| *id <= MAX_SPS_ID)?,
        })
    }
}

/// Start of the header of a slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliceStart {
    /// First macroblock: those of a picture follow in increasing order.
    pub first_macroblock: u32,
    /// Type, 0 to 9 (H.264, table 7-6).
    pub slice_type: u32,
    /// Identifier of its PPS.
    pub pps: u32,
}

impl SliceStart {
    /// Reads the start of a slice (whole NAL). `None` if it is unreadable or
    /// absurd.
    pub fn read(nal: &[u8]) -> Option<Self> {
        let payload = unescape(prefix(nal, MAX_HEADER_BYTES)?);
        let mut bits = Bits::new(&payload);
        Some(Self {
            first_macroblock: bits.ue()?,
            slice_type: bits.ue().filter(|kind| *kind <= 9)?,
            pps: bits.ue().filter(|id| *id <= MAX_PPS_ID)?,
        })
    }

    /// Is it a B slice, which the negotiated profile forbids?
    pub fn is_b(self) -> bool {
        self.slice_type % 5 == 1
    }
}

/// Payload of a NAL, without its header, cut to `length` bytes.
fn prefix(nal: &[u8], length: usize) -> Option<&[u8]> {
    let payload = nal.get(1..)?;
    Some(payload.get(..length).unwrap_or(payload))
}
