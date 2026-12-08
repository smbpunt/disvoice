//! Codec Opus (libopus compilée par le crate `opus`), 48 kHz, trames de
//! 20 ms : la voix en mono, au débit du canal (F26) ; le son d'un partage
//! d'écran en stéréo à 128 kbit/s (F122, F123), sans aucun traitement de la
//! voix (ni annulation d'écho, ni réduction de bruit).

use disvoice_protocol::Bitrate;
use opus::{Application, Channels, Decoder, Encoder};

use super::{AudioError, BoundedSetting, FRAME_SAMPLES, SAMPLE_RATE};

/// Taille maximale d'un paquet Opus.
const MAX_PACKET: usize = 1275;

/// Échantillons entrelacés (gauche, droite) d'une trame stéréo de 20 ms.
pub(crate) const STEREO_FRAME_SAMPLES: usize = 2 * FRAME_SAMPLES;

/// Débit du son d'un partage d'écran, en bit/s.
#[cfg(feature = "share")]
const SHARE_AUDIO_BITS: i32 = 128_000;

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
        let bits =
            i32::try_from(bits).map_err(|_| AudioError::OutOfRange(BoundedSetting::Bitrate))?;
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

/// Encodeur du son d'un partage d'écran : stéréo, 128 kbit/s, réglé pour
/// la musique et le son des applications plutôt que pour la voix.
#[cfg(feature = "share")]
pub(crate) struct ShareAudioEncoder {
    encoder: Encoder,
    packet: [u8; MAX_PACKET],
}

#[cfg(feature = "share")]
impl ShareAudioEncoder {
    pub(crate) fn new() -> Result<Self, AudioError> {
        let mut encoder = Encoder::new(SAMPLE_RATE, Channels::Stereo, Application::Audio)
            .map_err(AudioError::codec)?;
        encoder
            .set_bitrate(opus::Bitrate::Bits(SHARE_AUDIO_BITS))
            .map_err(AudioError::codec)?;
        Ok(Self {
            encoder,
            packet: [0; MAX_PACKET],
        })
    }

    /// Encode une trame stéréo entrelacée de 20 ms ; rend le paquet.
    pub(crate) fn encode(
        &mut self,
        frame: &[f32; STEREO_FRAME_SAMPLES],
    ) -> Result<&[u8], AudioError> {
        let len = self
            .encoder
            .encode_float(frame, &mut self.packet)
            .map_err(AudioError::codec)?;
        Ok(&self.packet[..len])
    }
}

/// Décodeur du son d'un partage d'écran, stéréo.
pub(crate) struct ShareAudioDecoder {
    decoder: Decoder,
}

impl ShareAudioDecoder {
    pub(crate) fn new() -> Result<Self, AudioError> {
        let decoder = Decoder::new(SAMPLE_RATE, Channels::Stereo).map_err(AudioError::codec)?;
        Ok(Self { decoder })
    }

    /// Décode un paquet en une trame stéréo entrelacée de 20 ms ; un paquet
    /// vide masque une trame perdue.
    pub(crate) fn decode(
        &mut self,
        packet: &[u8],
        frame: &mut [f32; STEREO_FRAME_SAMPLES],
    ) -> Result<(), AudioError> {
        // `decode_float` compte les échantillons par canal.
        let per_channel = self
            .decoder
            .decode_float(packet, frame, false)
            .map_err(AudioError::codec)?;
        let len = (2 * per_channel).min(STEREO_FRAME_SAMPLES);
        frame[len..].fill(0.0);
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

    #[cfg(feature = "share")]
    #[test]
    fn share_audio_keeps_left_and_right_apart() {
        let (left, right) = (sine(440.0, 0.4, 48_000), sine(1_000.0, 0.2, 48_000));
        let mut encoder = ShareAudioEncoder::new().unwrap();
        let mut decoder = ShareAudioDecoder::new().unwrap();
        let (mut decoded_left, mut decoded_right) = (Vec::new(), Vec::new());
        for (left, right) in frames(&left).zip(frames(&right)) {
            let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
            for (index, pair) in stereo.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                pair.copy_from_slice(&[left[index], right[index]]);
            }
            let packet = encoder.encode(&stereo).unwrap().to_vec();
            // 128 kbit/s : environ 320 octets par trame de 20 ms.
            assert!(packet.len() <= MAX_PACKET);
            let mut out = [0.0; STEREO_FRAME_SAMPLES];
            decoder.decode(&packet, &mut out).unwrap();
            decoded_left.extend(out.iter().step_by(2));
            decoded_right.extend(out.iter().skip(1).step_by(2));
        }
        // Après la mise en route du codec : chaque canal garde sa hauteur
        // et son niveau.
        let (decoded_left, decoded_right) = (&decoded_left[9_600..], &decoded_right[9_600..]);
        let crossings = |signal: &[f32]| rising_zero_crossings(signal) as i64;
        assert!((crossings(decoded_left) - crossings(&left[9_600..])).abs() <= 2);
        assert!((crossings(decoded_right) - crossings(&right[9_600..])).abs() <= 2);
        assert!(rms(decoded_left) > 1.5 * rms(decoded_right));
        // Trame perdue : masquée, sans saturation.
        let mut out = [0.0; STEREO_FRAME_SAMPLES];
        decoder.decode(&[], &mut out).unwrap();
        assert!(out.iter().all(|sample| sample.abs() <= 1.0));
    }
}
