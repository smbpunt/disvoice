//! Format du son capturé par le bouclage WASAPI et sa conversion vers ce
//! qu'attend la chaîne (fonctions pures, F122) : stéréo entrelacé, 48 kHz,
//! `f32`. La fréquence est toujours demandée à 48 kHz : le rééchantillonnage
//! éventuel est fait par WASAPI (`AUTOCONVERTPCM`). Ne restent ici que le
//! type des échantillons et le nombre de canaux, convertis sans allocation
//! (appelé dans le fil de capture du son).

/// Fréquence demandée au bouclage, celle de la chaîne.
pub(super) const SAMPLE_RATE: u32 = 48_000;

/// `WAVE_FORMAT_PCM` (entiers).
pub(super) const WAVE_FORMAT_PCM: u16 = 1;

/// `WAVE_FORMAT_IEEE_FLOAT` (flottants 32 bits).
pub(super) const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

/// Type des échantillons capturés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SampleType {
    /// Flottant 32 bits, de -1 à 1.
    F32,
    /// Entier signé 16 bits.
    I16,
}

/// Format demandé au bouclage (toujours 48 kHz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CaptureFormat {
    pub(super) sample: SampleType,
    pub(super) channels: u16,
}

impl CaptureFormat {
    /// Octets d'un échantillon.
    pub(super) fn sample_bytes(self) -> usize {
        match self.sample {
            SampleType::F32 => 4,
            SampleType::I16 => 2,
        }
    }

    /// Octets d'une trame (tous les canaux d'un instant).
    pub(super) fn frame_bytes(self) -> usize {
        self.sample_bytes() * usize::from(self.channels)
    }

    /// Étiquette `wFormatTag` du `WAVEFORMATEX` correspondant.
    pub(super) fn format_tag(self) -> u16 {
        match self.sample {
            SampleType::F32 => WAVE_FORMAT_IEEE_FLOAT,
            SampleType::I16 => WAVE_FORMAT_PCM,
        }
    }
}

/// Formats essayés, dans l'ordre, à l'initialisation du bouclage, tous
/// avec la conversion de WASAPI (`AUTOCONVERTPCM`) comme dans l'exemple
/// « ApplicationLoopback » de Microsoft : le format de la chaîne d'abord,
/// puis des entiers 16 bits (le format de l'exemple, le plus sûr).
pub(super) const ATTEMPTS: [CaptureFormat; 2] = [STEREO_F32, STEREO_I16];

/// Champs du `WAVEFORMATEX` d'un format, à 48 kHz.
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
    /// Champs du `WAVEFORMATEX` demandé pour ce format.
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

/// Convertit un paquet de `frames` trames (`bytes` vide : silence) et le
/// passe à `write` par morceaux de la taille de `scratch` (stéréo
/// entrelacé). N'alloue rien.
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

/// Valeur d'un échantillon en `f32` de -1 à 1.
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

/// Convertit des trames capturées (`input`, entrelacées au `format`) en
/// stéréo entrelacé `f32` dans `output` ; rend le nombre de trames
/// écrites, borné par la place dans `output` et par les trames entières de
/// `input`. Mono : copié sur les deux voies ; plus de deux canaux : avant
/// gauche et avant droit (les deux premiers, ordre de `WAVEFORMATEXTENSIBLE`).
/// N'alloue rien.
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
        // Place pour une seule trame : une seule écrite.
        let mut short = [0.0; 3];
        assert_eq!(to_stereo(STEREO_F32, &input, &mut short), 1);
        // Trame incomplète ignorée.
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

    /// Tout ce que `write_packet` écrit, morceau par morceau.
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
        // Trois trames, place pour deux : deux morceaux.
        assert_eq!(
            written(STEREO_F32, &input, 3, 4),
            vec![vec![0.1, 0.2, 0.3, 0.4], vec![0.5, 0.6]]
        );
        assert!(written(STEREO_F32, &input, 0, 4).is_empty());
        assert!(
            written(STEREO_F32, &input, 3, 1).is_empty(),
            "tampon sans trame entière"
        );
    }

    #[test]
    fn silent_packets_become_zeros_of_the_announced_length() {
        // Paquet marqué silencieux : aucun octet, mais cinq trames de zéros.
        let chunks = written(STEREO_I16, &[], 5, 4);
        assert_eq!(chunks, vec![vec![0.0; 4], vec![0.0; 4], vec![0.0; 2]]);
    }
}
