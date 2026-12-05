//! Chaîne de réception, sans périphérique : trames Opus reçues → tampon de
//! gigue par locuteur → décodage (masquage des pertes) → volume par
//! utilisateur (F24) → mixage, par trames de 20 ms à 48 kHz. Les sons
//! d'interface (F58) s'ajoutent au mixage.
//!
//! Le son du partage regardé (F122, F123) suit le même chemin dans sa
//! propre voie : tampon de gigue, décodage stéréo, volume du partage, puis
//! ajout à la voix (mono, recopiée à gauche et à droite) dans la trame
//! stéréo jouée. « Casque coupé » le coupe aussi. Le limiteur passe une
//! seule fois, sur la trame stéréo finale ([`PlaybackPipeline::render`]).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use disvoice_protocol::UserId;

use super::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder, VoiceDecoder};
use super::cue::{CueKind, CuePlayer};
use super::jitter::{JitterBuffer, Playout};
use super::mixer::{add_share, add_voice, limit, spread};
use super::settings::{CueVolume, MuteState, Toggle, UserVolume};
use super::{AudioError, FRAME_SAMPLES, IncomingFrame};

/// Un locuteur muet depuis ce délai est oublié (tampon et décodeur).
const IDLE_SPEAKER: Duration = Duration::from_secs(10);

/// Voix d'un autre participant.
struct Speaker {
    jitter: JitterBuffer,
    decoder: VoiceDecoder,
    last_frame: Duration,
}

/// Son du partage regardé : celui d'un seul partageur à la fois.
struct ShareStream {
    sharer: UserId,
    jitter: JitterBuffer,
    decoder: ShareAudioDecoder,
    last_frame: Duration,
}

/// Chaîne de réception.
pub(crate) struct PlaybackPipeline {
    speakers: HashMap<UserId, Speaker>,
    volumes: BTreeMap<UserId, UserVolume>,
    mute: MuteState,
    cues: CuePlayer,
    voice: [f32; FRAME_SAMPLES],
    mix: [f32; FRAME_SAMPLES],
    share: Option<ShareStream>,
    share_volume: UserVolume,
    share_frame: [f32; STEREO_FRAME_SAMPLES],
    stereo: [f32; STEREO_FRAME_SAMPLES],
}

impl PlaybackPipeline {
    /// Chaîne de réception, avec son lecteur de sons d'interface.
    pub(crate) fn new(
        volumes: BTreeMap<UserId, UserVolume>,
        mute: MuteState,
        cues: CuePlayer,
    ) -> Self {
        Self {
            speakers: HashMap::new(),
            volumes,
            mute,
            cues,
            voice: [0.0; FRAME_SAMPLES],
            mix: [0.0; FRAME_SAMPLES],
            share: None,
            share_volume: UserVolume::NORMAL,
            share_frame: [0.0; STEREO_FRAME_SAMPLES],
            stereo: [0.0; STEREO_FRAME_SAMPLES],
        }
    }

    /// Case « Sons d'interface » (F60).
    pub(crate) fn set_cues(&mut self, enabled: Toggle) {
        self.cues.set_enabled(enabled);
    }

    /// Volume des sons d'interface (F60).
    pub(crate) fn set_cue_volume(&mut self, volume: CueVolume) {
        self.cues.set_volume(volume);
    }

    /// Lance un son d'interface (F58) ; casque coupé, rien n'est joué, sauf
    /// « Casque coupé » lui-même (F138).
    pub(crate) fn play_cue(&mut self, kind: CueKind) {
        if self.mute.plays() || kind.plays_when_deafened() {
            self.cues.start(kind);
        }
    }

    /// Un son d'interface est-il en cours ?
    pub(crate) fn cue_playing(&self) -> bool {
        self.cues.is_playing()
    }

    /// Oublie les voix et le son du partage reçus (canal quitté) ; un son
    /// d'interface en cours continue.
    pub(crate) fn forget_voices(&mut self) {
        self.speakers.clear();
        self.share = None;
    }

    /// Volume du partage regardé (F123), à part de celui des voix.
    pub(crate) fn set_share_volume(&mut self, volume: UserVolume) {
        self.share_volume = volume;
    }

    /// Range une trame du son du partage reçue à `now`. Une trame d'un
    /// autre partageur (bascule) remplace la voie : horloges différentes.
    pub(crate) fn push_share(
        &mut self,
        frame: IncomingFrame,
        now: Duration,
    ) -> Result<(), AudioError> {
        if self
            .share
            .as_ref()
            .is_none_or(|stream| stream.sharer != frame.user_id)
        {
            self.share = Some(ShareStream {
                sharer: frame.user_id,
                jitter: JitterBuffer::new(),
                decoder: ShareAudioDecoder::new()?,
                last_frame: now,
            });
        }
        let Some(stream) = self.share.as_mut() else {
            return Ok(());
        };
        stream.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        stream.jitter.push(index, frame.payload, now);
        Ok(())
    }

    /// Ajoute le son du partage à la trame mono `voice` (voix, sons
    /// d'interface, relecture du test du micro) et rend la trame stéréo
    /// entrelacée à jouer, passée une fois au limiteur.
    pub(crate) fn render(
        &mut self,
        voice: &[f32; FRAME_SAMPLES],
        now: Duration,
    ) -> &[f32; STEREO_FRAME_SAMPLES] {
        spread(voice, &mut self.stereo);
        if self
            .share
            .as_ref()
            .is_some_and(|stream| now.saturating_sub(stream.last_frame) >= IDLE_SPEAKER)
        {
            self.share = None;
        }
        if let Some(stream) = &mut self.share {
            let playout = stream.jitter.pop(now);
            if self.mute.plays() && decode_share(stream, playout, &mut self.share_frame) {
                add_share(&mut self.stereo, &self.share_frame, self.share_volume);
            }
        }
        limit(&mut self.stereo);
        &self.stereo
    }

    pub(crate) fn set_volume(&mut self, user: UserId, volume: UserVolume) {
        self.volumes.insert(user, volume);
    }

    /// Remplace tous les volumes (autre serveur, autres identifiants).
    pub(crate) fn set_volumes(&mut self, volumes: BTreeMap<UserId, UserVolume>) {
        self.volumes = volumes;
    }

    /// Casque coupé (F21) : plus rien n'est joué, son d'interface compris,
    /// sauf « Casque coupé » qui finit de passer (F137).
    pub(crate) fn set_mute(&mut self, mute: MuteState) {
        self.mute = mute;
        if !mute.plays() {
            self.cues.deafen();
        }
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

    /// Mixe les 20 ms suivantes, à `now` : voix, puis son d'interface, sans
    /// limiteur (il passe dans [`Self::render`]).
    pub(crate) fn voices(&mut self, now: Duration) -> &[f32; FRAME_SAMPLES] {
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
        self.cues.add_to(&mut self.mix);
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

/// Décode ou masque la trame du partage ; `false` s'il n'y a rien à jouer.
fn decode_share(
    stream: &mut ShareStream,
    playout: Playout,
    frame: &mut [f32; STEREO_FRAME_SAMPLES],
) -> bool {
    let result = match playout {
        Playout::Idle => return false,
        Playout::Frame(packet) => stream
            .decoder
            .decode(&packet, frame)
            .or_else(|_| stream.decoder.decode(&[], frame)),
        Playout::Lost => stream.decoder.decode(&[], frame),
    };
    match result {
        Ok(()) => true,
        Err(error) => {
            tracing::debug!("décodage du son du partage : {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests;
