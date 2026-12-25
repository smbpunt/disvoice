//! Bits of a NAL.

/// Removes the escape bytes (`00 00 03` → `00 00`).
pub fn unescape(payload: &[u8]) -> Vec<u8> {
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

/// Bit reader, most significant bit first. `None` past the end.
#[derive(Debug)]
pub struct Bits<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    /// Reads these bytes, without escape bytes ([`unescape`]), from the first.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Next bit.
    pub fn bit(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.position / 8)?;
        let bit = (byte >> (7 - self.position % 8)) & 1;
        self.position += 1;
        Some(u32::from(bit))
    }

    /// Next unsigned Exp-Golomb integer; a signed one takes the same bits.
    pub fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        // At most 31 bits after the leading 1: fits in a `u32`.
        let coded = (0..zeros).try_fold(1u32, |value, _| Some(value << 1 | self.bit()?))?;
        Some(coded - 1)
    }
}
