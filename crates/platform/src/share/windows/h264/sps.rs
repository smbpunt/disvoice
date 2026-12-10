//! Reading of an H.264 SPS (pure functions): displayed frame size,
//! cropping included. The Media Foundation decoder returns buffers
//! aligned to 16 rows (1088 for 1080p): the true size comes
//! from here.

/// Profiles whose SPS carries the chroma format and the bit depth
/// (H.264, 7.3.2.1.1).
const HIGH_PROFILES: [u8; 12] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134];

/// Removes the escape bytes (`00 00 03` → `00 00`).
pub(super) fn unescape(payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(payload.len());
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        bytes.push(byte);
    }
    bytes
}

/// Bit reader, most significant bit first.
pub(super) struct Bits<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(super) fn bit(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.position / 8)?;
        let bit = (byte >> (7 - self.position % 8)) & 1;
        self.position += 1;
        Some(u32::from(bit))
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        (0..count).try_fold(0u32, |value, _| Some(value << 1 | self.bit()?))
    }

    /// Unsigned Exp-Golomb.
    pub(super) fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let rest = self.bits(zeros)?;
        Some(((1u64 << zeros) - 1 + u64::from(rest)).min(u64::from(u32::MAX)) as u32)
    }

    /// Signed Exp-Golomb (the value is only skipped here).
    fn se(&mut self) -> Option<()> {
        self.ue().map(drop)
    }
}

/// Skips the "high" part of an SPS; returns `chroma_format_idc`. `None`
/// if the SPS carries quantisation matrices (never seen here).
fn chroma_format(bits: &mut Bits<'_>, profile: u8) -> Option<u32> {
    if !HIGH_PROFILES.contains(&profile) {
        return Some(1);
    }
    let chroma = bits.ue()?;
    if chroma == 3 {
        bits.bit()?;
    }
    bits.ue()?;
    bits.ue()?;
    bits.bit()?;
    if bits.bit()? == 1 {
        return None;
    }
    Some(chroma)
}

/// Skips the picture order (`pic_order_cnt_type` and its fields).
fn skip_picture_order(bits: &mut Bits<'_>) -> Option<()> {
    bits.ue()?;
    match bits.ue()? {
        0 => {
            bits.ue()?;
        }
        1 => {
            bits.bit()?;
            bits.se()?;
            bits.se()?;
            let cycle = bits.ue()?;
            for _ in 0..cycle.min(255) {
                bits.se()?;
            }
        }
        _ => {}
    }
    Some(())
}

/// Displayed width and height described by an SPS (whole NAL, header
/// included, without start code), cropping applied. `None` if the SPS is
/// unreadable.
pub(in crate::share::windows) fn picture_size(nal: &[u8]) -> Option<(u32, u32)> {
    let payload = unescape(nal.get(1..)?);
    let profile = *payload.first()?;
    let mut bits = Bits::new(payload.get(3..)?);
    bits.ue()?;
    let chroma = chroma_format(&mut bits, profile)?;
    skip_picture_order(&mut bits)?;
    bits.ue()?;
    bits.bit()?;
    let width_mbs = bits.ue()?.checked_add(1)?;
    let height_units = bits.ue()?.checked_add(1)?;
    let frame_mbs_only = bits.bit()?;
    if frame_mbs_only == 0 {
        bits.bit()?;
    }
    bits.bit()?;
    let crop = if bits.bit()? == 1 {
        [bits.ue()?, bits.ue()?, bits.ue()?, bits.ue()?]
    } else {
        [0; 4]
    };
    // Cropping units (H.264, table 6-1 and equations 7-19 to 7-22).
    let (sub_width, sub_height): (u32, u32) = match chroma {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let field = 2 - frame_mbs_only;
    let (unit_x, unit_y) = if chroma == 0 {
        (1, field)
    } else {
        (sub_width, sub_height * field)
    };
    let width = width_mbs.checked_mul(16)?;
    let height = height_units.checked_mul(16)?.checked_mul(field)?;
    let width = width.checked_sub(unit_x.checked_mul(crop[0].checked_add(crop[1])?)?)?;
    let height = height.checked_sub(unit_y.checked_mul(crop[2].checked_add(crop[3])?)?)?;
    (width > 0 && height > 0).then_some((width, height))
}
