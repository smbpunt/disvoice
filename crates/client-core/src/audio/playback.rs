//! Chaîne de réception, sans périphérique : trames Opus reçues → tampon de
//! gigue par locuteur → décodage (masquage des pertes) → volume par
//! utilisateur (F24) → mixage, par trames de 20 ms à 48 kHz.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use disvoice_protocol::UserId;

use super::codec::VoiceDecoder;
use super::jitter::{JitterBuffer, Playout};
use super::mixer::{add_voice, limit};
use super::settings::{MuteState, UserVolume};
use super::{AudioError, FRAME_SAMPLES, IncomingFrame};

/// Un locuteur muet depuis ce délai est oublié (tampon et décodeur).
const IDLE_SPEAKER: Duration = Duration::from_secs(10);

/// Voix d'un autre participant.
struct Speaker {
    jitter: JitterBuffer,
    decoder: VoiceDecoder,
    last_frame: Duration,
}

/// Chaîne de réception.
pub(crate) struct PlaybackPipeline {
    speakers: HashMap<UserId, Speaker>,
    volumes: BTreeMap<UserId, UserVolume>,
    mute: MuteState,
    voice: [f32; FRAME_SAMPLES],
    mix: [f32; FRAME_SAMPLES],
}

impl PlaybackPipeline {
    pub(crate) fn new(volumes: BTreeMap<UserId, UserVolume>, mute: MuteState) -> Self {
        Self {
            speakers: HashMap::new(),
            volumes,
            mute,
            voice: [0.0; FRAME_SAMPLES],
            mix: [0.0; FRAME_SAMPLES],
        }
    }

    pub(crate) fn set_volume(&mut self, user: UserId, volume: UserVolume) {
        self.volumes.insert(user, volume);
    }

    /// Remplace tous les volumes (autre serveur, autres identifiants).
    pub(crate) fn set_volumes(&mut self, volumes: BTreeMap<UserId, UserVolume>) {
        self.volumes = volumes;
    }

    /// Casque coupé (F21) : plus rien n'est joué.
    pub(crate) fn set_mute(&mut self, mute: MuteState) {
        self.mute = mute;
    }

    /// Range une trame reçue à `now`.
    pub(crate) fn push(&mut self, frame: IncomingFrame, now: Duration) -> Result<(), AudioError> {
        let speaker = match self.speakers.entry(frame.user_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Speaker {
                jitter: JitterBuffer::new(),
                decoder: VoiceDecoder::new()?,
                last_frame: now,
            }),
        };
        speaker.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        speaker.jitter.push(index, frame.payload, now);
        Ok(())
    }

    /// Mixe les 20 ms suivantes, à `now`.
    pub(crate) fn mix(&mut self, now: Duration) -> &[f32; FRAME_SAMPLES] {
        self.mix.fill(0.0);
        self.speakers
            .retain(|_, speaker| now.saturating_sub(speaker.last_frame) < IDLE_SPEAKER);
        for (user, speaker) in &mut self.speakers {
            let playout = speaker.jitter.pop(now);
            if !self.mute.plays() || !decode(speaker, playout, &mut self.voice) {
                continue;
            }
            let volume = self.volumes.get(user).copied().unwrap_or_default();
            add_voice(&mut self.mix, &self.voice, volume);
        }
        limit(&mut self.mix);
        &self.mix
    }
}

/// Décode ou masque la trame du locuteur ; `false` s'il n'y a rien à jouer.
fn decode(speaker: &mut Speaker, playout: Playout, voice: &mut [f32; FRAME_SAMPLES]) -> bool {
    let result = match playout {
        Playout::Idle => return false,
        Playout::Frame(packet) => speaker
            .decoder
            .decode(&packet, voice)
            .or_else(|_| speaker.decoder.conceal(voice)),
        Playout::Lost => speaker.decoder.conceal(voice),
    };
    match result {
        Ok(()) => true,
        Err(error) => {
            tracing::debug!("décodage de la voix : {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests;
