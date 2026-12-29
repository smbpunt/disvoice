//! Opus codec (libopus compiled by the `opus` crate), 48 kHz, 20 ms
//! frames: voice in mono, at the channel bitrate (F26); the sound of a screen
//! share in stereo at 128 kbit/s (F122, F123), without any voice
//! processing (no echo cancellation, no noise reduction).

use disvoice_protocol::Bitrate;
use opus::{Application, Channels, Decoder, Encoder};

use super::{AudioError, BoundedSetting, FRAME_SAMPLES, SAMPLE_RATE};

/// Maximum size of an Opus packet.
const MAX_PACKET: usize = 1275;

/// Interleaved samples (left, right) of a 20 ms stereo frame.
pub(crate) const STEREO_FRAME_SAMPLES: usize = 2 * FRAME_SAMPLES;

/// Bitrate of the screen-share sound, in bit/s.
#[cfg(feature = "share")]
const SHARE_AUDIO_BITS: i32 = 128_000;

/// Local voice encoder.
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

    /// Sets the bitrate (F26).
    pub(crate) fn set_bitrate(&mut self, bitrate: Bitrate) -> Result<(), AudioError> {
        let bits = u32::from(bitrate) * 1000;
        let bits =
            i32::try_from(bits).map_err(|_| AudioError::OutOfRange(BoundedSetting::Bitrate))?;
        self.encoder
            .set_bitrate(opus::Bitrate::Bits(bits))
            .map_err(AudioError::codec)
    }

    /// Starts afresh: a frame also carries the last milliseconds of the
    /// previous one, which must not go out after an opening (F447).
    pub(crate) fn reset(&mut self) -> Result<(), AudioError> {
        self.encoder.reset_state().map_err(AudioError::codec)
    }

    /// Encodes a 20 ms frame; returns the packet.
    pub(crate) fn encode(&mut self, frame: &[f32; FRAME_SAMPLES]) -> Result<&[u8], AudioError> {
        let len = self
            .encoder
            .encode_float(frame, &mut self.packet)
            .map_err(AudioError::codec)?;
        Ok(&self.packet[..len])
    }
}

/// Decoder of a speaker's voice.
pub(crate) struct VoiceDecoder {
    decoder: Decoder,
}

impl VoiceDecoder {
    pub(crate) fn new() -> Result<Self, AudioError> {
        let decoder = Decoder::new(SAMPLE_RATE, Channels::Mono).map_err(AudioError::codec)?;
        Ok(Self { decoder })
    }

    /// Decodes a packet into a 20 ms frame.
    pub(crate) fn decode(
        &mut self,
        packet: &[u8],
        frame: &mut [f32; FRAME_SAMPLES],
    ) -> Result<(), AudioError> {
        self.decode_into(packet, frame)
    }

    /// Conceals a lost frame (Opus PLC).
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

/// Encoder of the screen-share sound: stereo, 128 kbit/s, tuned for
/// music and application sound rather than voice.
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

    /// Encodes a 20 ms interleaved stereo frame; returns the packet.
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

/// Decoder of the screen-share sound, stereo.
pub(crate) struct ShareAudioDecoder {
    decoder: Decoder,
}

impl ShareAudioDecoder {
    pub(crate) fn new() -> Result<Self, AudioError> {
        let decoder = Decoder::new(SAMPLE_RATE, Channels::Stereo).map_err(AudioError::codec)?;
        Ok(Self { decoder })
    }

    /// Decodes a packet into a 20 ms interleaved stereo frame; an empty
    /// packet conceals a lost frame.
    pub(crate) fn decode(
        &mut self,
        packet: &[u8],
        frame: &mut [f32; STEREO_FRAME_SAMPLES],
    ) -> Result<(), AudioError> {
        // `decode_float` counts samples per channel.
        let per_channel = self
            .decoder
            .decode_float(packet, frame, false)
            .map_err(AudioError::codec)?;
        let len = (2 * per_channel).min(STEREO_FRAME_SAMPLES);
        frame[len..].fill(0.0);
        Ok(())
    }

    /// Forgets the frames decoded so far: the next one follows none of them.
    pub(crate) fn reset(&mut self) -> Result<(), AudioError> {
        self.decoder.reset_state().map_err(AudioError::codec)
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
        // After the codec warms up, same level and same pitch.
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
        // One second of signal: about 4 KB at 32 kbit/s, 16 KB at 128.
        assert!(low < 5_000, "{low} bytes at 32 kbit/s");
        assert!(high > 2 * low, "{high} bytes at 128 kbit/s");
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
        // The lost frame is extrapolated: neither abrupt silence nor saturation.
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
        // After the codec warms up: each channel keeps its pitch
        // and its level.
        let (decoded_left, decoded_right) = (&decoded_left[9_600..], &decoded_right[9_600..]);
        let crossings = |signal: &[f32]| rising_zero_crossings(signal) as i64;
        assert!((crossings(decoded_left) - crossings(&left[9_600..])).abs() <= 2);
        assert!((crossings(decoded_right) - crossings(&right[9_600..])).abs() <= 2);
        assert!(rms(decoded_left) > 1.5 * rms(decoded_right));
        // Lost frame: concealed, without saturation.
        let mut out = [0.0; STEREO_FRAME_SAMPLES];
        decoder.decode(&[], &mut out).unwrap();
        assert!(out.iter().all(|sample| sample.abs() <= 1.0));
    }
}
