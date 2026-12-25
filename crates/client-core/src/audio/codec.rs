//! Opus codec (libopus compiled by the `opus` crate), 48 kHz, 20 ms
//! frames: voice in mono, at the channel bitrate (F26); the sound of a screen
//! share in stereo at 128 kbit/s (F122, F123), without any voice
//! processing (no echo cancellation, no noise reduction).

use disvoice_protocol::Bitrate;
use opus::{Application, Channels, Decoder, Encoder};

use super::{AudioError, BoundedSetting, FRAME_SAMPLES, SAMPLE_RATE};
use rumble::RumbleFilter;

/// Maximum size of an Opus packet.
const MAX_PACKET: usize = 1275;

/// Interleaved samples (left, right) of a 20 ms stereo frame.
pub(crate) const STEREO_FRAME_SAMPLES: usize = 2 * FRAME_SAMPLES;

/// Bitrate of the screen-share sound, in bit/s.
#[cfg(feature = "share")]
const SHARE_AUDIO_BITS: i32 = 128_000;

/// Bitrate, in kbit/s, from which the voice is encoded with the shortest delay:
/// 2.5 ms instead of 6.5. Above it, `Voip` no longer encodes speech in its own
/// way (SILK) but as `LowDelay` does (CELT), so a lost frame is concealed alike.
/// Below, it would be another codec.
const LOW_DELAY_FROM: u32 = 96;

/// How the voice is encoded at this bitrate.
fn application(bitrate: Bitrate) -> Application {
    if bitrate.kbps() >= LOW_DELAY_FROM {
        Application::LowDelay
    } else {
        Application::Voip
    }
}

/// What a packet needs from those before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prediction {
    Usual,
    /// Nothing for the next one: the decoder did not get those before it from
    /// this encoder.
    NotForNext,
}

/// Local voice encoder.
pub(crate) struct VoiceEncoder {
    encoder: Encoder,
    application: Application,
    prediction: Prediction,
    rumble: RumbleFilter,
    /// Last frame encoded since the last fresh start.
    last: Option<[f32; FRAME_SAMPLES]>,
    packet: [u8; MAX_PACKET],
}

impl VoiceEncoder {
    pub(crate) fn new(bitrate: Bitrate) -> Result<Self, AudioError> {
        let application = application(bitrate);
        Ok(Self {
            encoder: voice_encoder(application, bitrate)?,
            application,
            prediction: Prediction::Usual,
            rumble: RumbleFilter::default(),
            last: None,
            packet: [0; MAX_PACKET],
        })
    }

    /// Sets the bitrate (F26). Allocates when it changes the way of encoding,
    /// which Opus only takes before the first frame: another encoder follows.
    pub(crate) fn set_bitrate(&mut self, bitrate: Bitrate) -> Result<(), AudioError> {
        if application(bitrate) == self.application {
            return set_bits(&mut self.encoder, bitrate);
        }
        self.follow_with(application(bitrate), bitrate)
    }

    /// Another encoder takes over without a gap nor a jump in level: it first
    /// hears the previous frame, already sent, and its first packet does
    /// without those the decoder got from the other one.
    fn follow_with(
        &mut self,
        application: Application,
        bitrate: Bitrate,
    ) -> Result<(), AudioError> {
        let mut encoder = voice_encoder(application, bitrate)?;
        let mut rumble = RumbleFilter::default();
        if let Some(last) = &self.last {
            let last = filtered(application, &mut rumble, last);
            encoder
                .encode_float(&last, &mut self.packet)
                .map_err(AudioError::codec)?;
        }
        encoder
            .set_prediction_disabled(true)
            .map_err(AudioError::codec)?;
        self.prediction = Prediction::NotForNext;
        self.rumble = rumble;
        self.encoder = encoder;
        self.application = application;
        Ok(())
    }

    /// Starts afresh: a frame also carries the last milliseconds of the
    /// previous one, which must not go out after an opening (F447).
    pub(crate) fn reset(&mut self) -> Result<(), AudioError> {
        self.last = None;
        self.rumble = RumbleFilter::default();
        self.encoder.reset_state().map_err(AudioError::codec)
    }

    /// Encodes a 20 ms frame; returns the packet.
    pub(crate) fn encode(&mut self, frame: &[f32; FRAME_SAMPLES]) -> Result<&[u8], AudioError> {
        let filtered = filtered(self.application, &mut self.rumble, frame);
        let len = self
            .encoder
            .encode_float(&filtered, &mut self.packet)
            .map_err(AudioError::codec)?;
        if self.prediction == Prediction::NotForNext {
            self.encoder
                .set_prediction_disabled(false)
                .map_err(AudioError::codec)?;
            self.prediction = Prediction::Usual;
        }
        self.last = Some(*frame);
        Ok(&self.packet[..len])
    }
}

/// The frame without hum nor thumps, where Opus leaves them.
fn filtered(
    application: Application,
    rumble: &mut RumbleFilter,
    frame: &[f32; FRAME_SAMPLES],
) -> [f32; FRAME_SAMPLES] {
    match application {
        Application::LowDelay => rumble.apply(frame),
        Application::Voip | Application::Audio => *frame,
    }
}

/// New encoder: everything but the bitrate is left to Opus, whichever the
/// application.
fn voice_encoder(application: Application, bitrate: Bitrate) -> Result<Encoder, AudioError> {
    let mut encoder =
        Encoder::new(SAMPLE_RATE, Channels::Mono, application).map_err(AudioError::codec)?;
    set_bits(&mut encoder, bitrate)?;
    Ok(encoder)
}

fn set_bits(encoder: &mut Encoder, bitrate: Bitrate) -> Result<(), AudioError> {
    let bits = i32::try_from(bitrate.kbps() * 1000)
        .map_err(|_| AudioError::OutOfRange(BoundedSetting::Bitrate))?;
    encoder
        .set_bitrate(opus::Bitrate::Bits(bits))
        .map_err(AudioError::codec)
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
}

mod rumble;
#[cfg(test)]
mod tests;
