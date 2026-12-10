//! Format of the sound captured by the WASAPI loopback and its conversion to what
//! the pipeline expects (pure functions, F122): interleaved stereo, 48 kHz,
//! `f32`. The rate is always requested at 48 kHz: any resampling
//! is done by WASAPI (`AUTOCONVERTPCM`). Only the sample
//! type and the channel count remain here, converted without allocation
//! (called in the sound capture thread).

/// Rate requested from the loopback, the pipeline's.
pub(super) const SAMPLE_RATE: u32 = 48_000;

/// `WAVE_FORMAT_PCM` (integers).
pub(super) const WAVE_FORMAT_PCM: u16 = 1;

/// `WAVE_FORMAT_IEEE_FLOAT` (32-bit floats).
pub(super) const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

/// Type of the captured samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SampleType {
    /// 32-bit float, from -1 to 1.
    F32,
    /// 16-bit signed integer.
    I16,
}

/// Format requested from the loopback (always 48 kHz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CaptureFormat {
    pub(super) sample: SampleType,
    pub(super) channels: u16,
}

impl CaptureFormat {
    /// Bytes of one sample.
    pub(super) fn sample_bytes(self) -> usize {
        match self.sample {
            SampleType::F32 => 4,
            SampleType::I16 => 2,
        }
    }

    /// Bytes of one frame (all channels of one instant).
    pub(super) fn frame_bytes(self) -> usize {
        self.sample_bytes() * usize::from(self.channels)
    }

    /// `wFormatTag` label of the corresponding `WAVEFORMATEX`.
    pub(super) fn format_tag(self) -> u16 {
        match self.sample {
            SampleType::F32 => WAVE_FORMAT_IEEE_FLOAT,
            SampleType::I16 => WAVE_FORMAT_PCM,
        }
    }
}

/// Formats tried, in order, at loopback initialisation, all
/// with WASAPI conversion (`AUTOCONVERTPCM`) as in Microsoft's
/// "ApplicationLoopback" sample: the pipeline's format first,
/// then 16-bit integers (the sample's format, the safest).
pub(super) const ATTEMPTS: [CaptureFormat; 2] = [STEREO_F32, STEREO_I16];

/// Fields of a format's `WAVEFORMATEX`, at 48 kHz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WaveFields {
    pub(super) tag: u16,
    pub(super) channels: u16,
    pub(super) samples_per_sec: u32,
    pub(super) avg_bytes_per_sec: u32,
    pub(super) block_align: u16,
    pub(super) bits_per_sample: u16,
}

impl CaptureFormat {
    /// Fields of the `WAVEFORMATEX` requested for this format.
    pub(super) fn wave_fields(self) -> WaveFields {
        let block = self.frame_bytes() as u16;
        WaveFields {
            tag: self.format_tag(),
            channels: self.channels,
            samples_per_sec: SAMPLE_RATE,
            avg_bytes_per_sec: SAMPLE_RATE * u32::from(block),
            block_align: block,
            bits_per_sample: (self.sample_bytes() * 8) as u16,
        }
    }
}

/// Converts a packet of `frames` frames (`bytes` empty: silence) and
/// passes it to `write` in chunks of the size of `scratch` (interleaved
/// stereo). Allocates nothing.
pub(super) fn write_packet(
    format: CaptureFormat,
    bytes: &[u8],
    frames: usize,
    scratch: &mut [f32],
    mut write: impl FnMut(&[f32]),
) {
    let chunk_frames = scratch.len() / 2;
    if chunk_frames == 0 {
        return;
    }
    let mut remaining = frames;
    let mut chunks = bytes.chunks(chunk_frames * format.frame_bytes().max(1));
    while remaining > 0 {
        let count = remaining.min(chunk_frames);
        let written = match chunks.next() {
            Some(chunk) if !bytes.is_empty() => to_stereo(format, chunk, scratch),
            _ => {
                scratch[..count * 2].fill(0.0);
                count
            }
        };
        write(&scratch[..written * 2]);
        remaining -= count;
    }
}

const STEREO_F32: CaptureFormat = CaptureFormat {
    sample: SampleType::F32,
    channels: 2,
};

const STEREO_I16: CaptureFormat = CaptureFormat {
    sample: SampleType::I16,
    channels: 2,
};

/// Value of a sample as `f32` from -1 to 1.
fn sample_at(format: CaptureFormat, bytes: &[u8]) -> f32 {
    match (format.sample, bytes) {
        (SampleType::F32, [a, b, c, d, ..]) => {
            let value = f32::from_le_bytes([*a, *b, *c, *d]);
            if value.is_finite() {
                value.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
        (SampleType::I16, [a, b, ..]) => f32::from(i16::from_le_bytes([*a, *b])) / 32_768.0,
        _ => 0.0,
    }
}

/// Converts captured frames (`input`, interleaved in `format`) into
/// interleaved `f32` stereo in `output`; returns the number of frames
/// written, bounded by the room in `output` and by the whole frames of
/// `input`. Mono: copied to both channels; more than two channels: front
/// left and front right (the first two, `WAVEFORMATEXTENSIBLE` order).
/// Allocates nothing.
pub(super) fn to_stereo(format: CaptureFormat, input: &[u8], output: &mut [f32]) -> usize {
    let frame_bytes = format.frame_bytes();
    if frame_bytes == 0 {
        return 0;
    }
    let sample_bytes = format.sample_bytes();
    let mut written = 0;
    for (frame, pair) in input
        .chunks_exact(frame_bytes)
        .zip(output.as_chunks_mut::<2>().0)
    {
        let left = sample_at(format, frame);
        let right = if format.channels >= 2 {
            sample_at(format, &frame[sample_bytes..])
        } else {
            left
        };
        pair[0] = left;
        pair[1] = right;
        written += 1;
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_f32(values: &[f32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn bytes_i16(values: &[i16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    #[test]
    fn stereo_float_is_copied_and_bounded() {
        let input = bytes_f32(&[0.5, -0.25, 2.0, f32::NAN]);
        let mut output = [9.0; 4];
        assert_eq!(to_stereo(STEREO_F32, &input, &mut output), 2);
        assert_eq!(output, [0.5, -0.25, 1.0, 0.0]);
        // Room for a single frame: only one written.
        let mut short = [0.0; 3];
        assert_eq!(to_stereo(STEREO_F32, &input, &mut short), 1);
        // Incomplete frame ignored.
        assert_eq!(to_stereo(STEREO_F32, &input[..12], &mut output), 1);
    }

    #[test]
    fn integers_mono_and_surround_become_stereo_float() {
        let mut output = [0.0; 4];
        let input = bytes_i16(&[16_384, -32_768]);
        assert_eq!(to_stereo(STEREO_I16, &input, &mut output[..2]), 1);
        assert_eq!(output[..2], [0.5, -1.0]);
        let mono = CaptureFormat {
            sample: SampleType::I16,
            channels: 1,
        };
        assert_eq!(
            to_stereo(mono, &bytes_i16(&[8_192, -8_192]), &mut output),
            2
        );
        assert_eq!(output, [0.25, 0.25, -0.25, -0.25]);
        let surround = CaptureFormat {
            sample: SampleType::F32,
            channels: 6,
        };
        let input = bytes_f32(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
        assert_eq!(to_stereo(surround, &input, &mut output), 1);
        assert_eq!(output[..2], [0.1, 0.2]);
        let silent = CaptureFormat {
            sample: SampleType::F32,
            channels: 0,
        };
        assert_eq!(to_stereo(silent, &input, &mut output), 0);
    }

    #[test]
    fn the_chain_format_is_tried_first() {
        assert_eq!(ATTEMPTS, [STEREO_F32, STEREO_I16]);
        assert_eq!(
            STEREO_F32.wave_fields(),
            WaveFields {
                tag: WAVE_FORMAT_IEEE_FLOAT,
                channels: 2,
                samples_per_sec: 48_000,
                avg_bytes_per_sec: 384_000,
                block_align: 8,
                bits_per_sample: 32,
            }
        );
        let fields = STEREO_I16.wave_fields();
        assert_eq!(
            (fields.tag, fields.block_align, fields.bits_per_sample),
            (WAVE_FORMAT_PCM, 4, 16)
        );
    }

    /// Everything `write_packet` writes, chunk by chunk.
    fn written(
        format: CaptureFormat,
        bytes: &[u8],
        frames: usize,
        scratch: usize,
    ) -> Vec<Vec<f32>> {
        let mut scratch = vec![0.0; scratch];
        let mut chunks = Vec::new();
        write_packet(format, bytes, frames, &mut scratch, |chunk| {
            chunks.push(chunk.to_vec())
        });
        chunks
    }

    #[test]
    fn packets_are_cut_to_the_scratch_buffer() {
        let input = bytes_f32(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
        // Three frames, room for two: two chunks.
        assert_eq!(
            written(STEREO_F32, &input, 3, 4),
            vec![vec![0.1, 0.2, 0.3, 0.4], vec![0.5, 0.6]]
        );
        assert!(written(STEREO_F32, &input, 0, 4).is_empty());
        assert!(
            written(STEREO_F32, &input, 3, 1).is_empty(),
            "buffer with no whole frame"
        );
    }

    #[test]
    fn silent_packets_become_zeros_of_the_announced_length() {
        // Packet flagged silent: no bytes, but five frames of zeros.
        let chunks = written(STEREO_I16, &[], 5, 4);
        assert_eq!(chunks, vec![vec![0.0; 4], vec![0.0; 4], vec![0.0; 2]]);
    }
}
