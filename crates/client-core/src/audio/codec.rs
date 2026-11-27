//! Codec Opus (libopus compilée par le crate `opus`) : mono, 48 kHz, trames
//! de 20 ms, débit réglé sur celui du canal (F26).

use disvoice_protocol::Bitrate;
use opus::{Application, Channels, Decoder, Encoder};

use super::{AudioError, FRAME_SAMPLES, SAMPLE_RATE};

/// Taille maximale d'un paquet Opus.
const MAX_PACKET: usize = 1275;

/// Encodeur de la voix locale.
pub(crate) struct VoiceEncoder {
    encoder: Encoder,
    packet: [u8; MAX_PACKET],
}

impl VoiceEncoder {
    pub(crate) fn new(bitrate: Bitrate) -> Result<Self, AudioError> {
        let encoder = Encoder::new(SAMPLE_RATE, Channels::Mono, Application::Voip)
            .map_err(AudioError::codec)?;
        let mut voice = Self {
            encoder,
            packet: [0; MAX_PACKET],
        };
        voice.set_bitrate(bitrate)?;
        Ok(voice)
    }

    /// Règle le débit (F26).
    pub(crate) fn set_bitrate(&mut self, bitrate: Bitrate) -> Result<(), AudioError> {
        let bits = u32::from(bitrate) * 1000;
        let bits = i32::try_from(bits).map_err(|_| AudioError::OutOfRange("débit"))?;
        self.encoder
            .set_bitrate(opus::Bitrate::Bits(bits))
            .map_err(AudioError::codec)
    }

    /// Encode une trame de 20 ms ; rend le paquet.
    pub(crate) fn encode(&mut self, frame: &[f32; FRAME_SAMPLES]) -> Result<&[u8], AudioError> {
        let len = self
            .encoder
            .encode_float(frame, &mut self.packet)
            .map_err(AudioError::codec)?;
        Ok(&self.packet[..len])
    }
}

/// Décodeur de la voix d'un locuteur.
pub(crate) struct VoiceDecoder {
    decoder: Decoder,
}

impl VoiceDecoder {
    pub(crate) fn new() -> Result<Self, AudioError> {
        let decoder = Decoder::new(SAMPLE_RATE, Channels::Mono).map_err(AudioError::codec)?;
        Ok(Self { decoder })
    }

    /// Décode un paquet en une trame de 20 ms.
    pub(crate) fn decode(
        &mut self,
        packet: &[u8],
        frame: &mut [f32; FRAME_SAMPLES],
    ) -> Result<(), AudioError> {
        self.decode_into(packet, frame)
    }

    /// Masque une trame perdue (PLC d'Opus).
    pub(crate) fn conceal(&mut self, frame: &mut [f32; FRAME_SAMPLES]) -> Result<(), AudioError> {
        self.decode_into(&[], frame)
    }

    fn decode_into(
        &mut self,
        packet: &[u8],
        frame: &mut [f32; FRAME_SAMPLES],
    ) -> Result<(), AudioError> {
        let len = self
            .decoder
            .decode_float(packet, frame, false)
            .map_err(AudioError::codec)?;
        if len != FRAME_SAMPLES {
            frame[len.min(FRAME_SAMPLES)..].fill(0.0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rising_zero_crossings, rms, sine};

    fn frames(signal: &[f32]) -> impl Iterator<Item = [f32; FRAME_SAMPLES]> + '_ {
        signal.as_chunks::<FRAME_SAMPLES>().0.iter().copied()
    }

    #[test]
    fn opus_round_trip_keeps_level_and_pitch() {
        let input = sine(440.0, 0.5, 48_000);
        let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
        let mut decoder = VoiceDecoder::new().unwrap();
        let mut output = Vec::new();
        for frame in frames(&input) {
            let packet = encoder.encode(&frame).unwrap().to_vec();
            assert!(!packet.is_empty() && packet.len() <= MAX_PACKET);
            let mut decoded = [0.0; FRAME_SAMPLES];
            decoder.decode(&packet, &mut decoded).unwrap();
            output.extend_from_slice(&decoded);
        }
        // Après la mise en route du codec, même niveau et même hauteur.
        let (input, output) = (&input[9_600..], &output[9_600..]);
        let ratio = rms(output) / rms(input);
        assert!((0.8..1.2).contains(&ratio), "rapport de niveau {ratio}");
        let crossings = rising_zero_crossings(output) as i64;
        assert!((crossings - rising_zero_crossings(input) as i64).abs() <= 2);
    }

    #[test]
    fn bitrate_follows_the_channel_setting() {
        let input = sine(440.0, 0.5, 48_000);
        let size = |kbps| {
            let mut encoder = VoiceEncoder::new(Bitrate::from_kbps(kbps).unwrap()).unwrap();
            frames(&input)
                .map(|frame| encoder.encode(&frame).unwrap().len())
                .sum::<usize>()
        };
        let (low, high) = (size(32), size(128));
        // Une seconde de signal : environ 4 Ko à 32 kbit/s, 16 Ko à 128.
        assert!(low < 5_000, "{low} octets à 32 kbit/s");
        assert!(high > 2 * low, "{high} octets à 128 kbit/s");
        let mut encoder = VoiceEncoder::new(Bitrate::from_kbps(32).unwrap()).unwrap();
        encoder
            .set_bitrate(Bitrate::from_kbps(128).unwrap())
            .unwrap();
    }

    #[test]
    fn lost_frames_are_concealed() {
        let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
        let mut decoder = VoiceDecoder::new().unwrap();
        let mut frame = [0.0; FRAME_SAMPLES];
        for input in frames(&sine(440.0, 0.5, 9_600)) {
            let packet = encoder.encode(&input).unwrap().to_vec();
            decoder.decode(&packet, &mut frame).unwrap();
        }
        // La trame perdue est extrapolée : ni silence brutal, ni saturation.
        decoder.conceal(&mut frame).unwrap();
        assert!(rms(&frame) > 0.05, "masquage {}", rms(&frame));
        assert!(frame.iter().all(|sample| sample.abs() <= 1.0));
        assert!(decoder.decode(&[0xFF; 3], &mut frame).is_err());
    }
}
