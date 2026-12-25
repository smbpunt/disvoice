//! Fake pictures of the load test and of the tests: what a relay reads of
//! them is true, the rest cannot be decoded.

use super::MACROBLOCK;

/// Start code written in front of each NAL.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// PPS 0, which refers to SPS 0.
const PPS: [u8; 4] = [0x68, 0xce, 0x38, 0x80];

/// Start of an IDR slice (I) and of an ordinary one (P): first macroblock 0,
/// PPS 0.
const IDR_SLICE: [u8; 3] = [0x65, 0x88, 0x84];
const SLICE: [u8; 3] = [0x41, 0x9a, 0x21];

/// Bit writer, most significant bit first.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    used: u32,
}

impl Writer {
    fn bits(&mut self, value: u32, count: u32) -> &mut Self {
        for shift in (0..count).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((value >> shift & 1) as u8) << (7 - self.used % 8);
            }
            self.used += 1;
        }
        self
    }

    /// Unsigned Exp-Golomb.
    fn ue(&mut self, value: u32) -> &mut Self {
        let coded = value.saturating_add(1);
        let length = 32 - coded.leading_zeros();
        self.bits(0, length - 1).bits(coded, length)
    }
}

/// SPS 0 of a Constrained Baseline stream (`42e01f`) that shows `width` ×
/// `height` pixels, even and not zero, coded in whole macroblocks.
pub fn baseline_sps(width: u32, height: u32) -> Vec<u8> {
    let macroblocks = |side: u32| side.div_ceil(MACROBLOCK).max(1);
    // Cropping counts by two pixels.
    let crop = |side: u32| (macroblocks(side) * MACROBLOCK).saturating_sub(side) / 2;
    let mut writer = Writer::default();
    // Identifier, `log2_max_frame_num_minus4`, picture order (that of the
    // decoding), one reference, no gap in the frame numbers.
    writer.ue(0).ue(0).ue(2).ue(1).bits(0, 1);
    writer.ue(macroblocks(width) - 1);
    writer.ue(macroblocks(height) - 1);
    // Whole frames, `direct_8x8_inference_flag`, cropping.
    writer.bits(0b111, 3);
    writer.ue(0).ue(crop(width)).ue(0).ue(crop(height));
    // No VUI, then the stop bit.
    writer.bits(0b01, 2);
    let mut nal = vec![0x67, 66, 0xe0, 31];
    let mut zeros = 0;
    for byte in writer.bytes {
        if zeros >= 2 && byte <= 3 {
            nal.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        nal.push(byte);
    }
    nal
}

/// Start of a fake picture in Annex B: SPS of this size, PPS and IDR slice
/// for a key frame, ordinary slice otherwise. The caller completes the slice
/// with bytes that imitate no start code.
pub fn fake_picture_head(keyframe: Option<(u32, u32)>) -> Vec<u8> {
    let mut data = Vec::new();
    let mut push = |nal: &[u8]| {
        data.extend_from_slice(&START_CODE);
        data.extend_from_slice(nal);
    };
    if let Some((width, height)) = keyframe {
        push(&baseline_sps(width, height));
        push(&PPS);
        push(&IDR_SLICE);
    } else {
        push(&SLICE);
    }
    data
}
