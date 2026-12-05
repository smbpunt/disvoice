//! Sons d'interface (F58, F59, F115, F135 à F138) : courtes formes d'onde
//! générées dans le code (aucun fichier audio), une par événement,
//! calculées une fois à la création du moteur, puis ajoutées au mixage
//! local par le thread de traitement. Elles ne passent jamais par
//! l'encodeur : rien n'est envoyé aux autres. Hors du vocal, un son est
//! joué seul (voir `cue_output`).
//!
//! Chaque son est une courte mélodie de deux ou trois notes, toutes de la
//! même durée totale ; deux événements n'ont jamais la même mélodie
//! (F138).

use std::f32::consts::TAU;

use super::SAMPLE_RATE;
use super::settings::{CueVolume, Toggle};

/// Son d'interface : un par événement (F138).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CueKind {
    /// Arrivée dans le canal : deux notes montantes.
    Joined,
    /// Départ du canal : deux notes descendantes.
    Left,
    /// Message qui me mentionne (F115) : deux notes aiguës montantes.
    Mention,
    /// Déplacé par un admin dans mon canal (F135, F136).
    MovedIn,
    /// Déplacé par un admin hors de mon canal (F136).
    MovedOut,
    /// Micro coupé par un admin (F135, F136).
    AdminMuted,
    /// Micro rétabli par un admin (F135, F136).
    AdminUnmuted,
    /// Sorti du vocal par un admin, ou canal devenu réservé (F135, F136).
    Removed,
    /// Expulsé du serveur (F135, F136).
    Kicked,
    /// Banni du serveur (F135, F136).
    Banned,
    /// Partage d'écran démarré dans mon canal (F136).
    ShareStarted,
    /// Partage d'écran arrêté par un admin (F135, F136).
    ShareStoppedByAdmin,
    /// Nommé admin (F135).
    Promoted,
    /// Rôle admin retiré (F135).
    Demoted,
    /// Mon micro coupé par ma bascule (F137).
    MicMuted,
    /// Mon micro rétabli par ma bascule (F137).
    MicUnmuted,
    /// Mon casque coupé par ma bascule (F137) : seul son joué casque coupé.
    Deafened,
    /// Mon casque rétabli par ma bascule (F137).
    Undeafened,
}

impl CueKind {
    /// Tous les sons, dans l'ordre de leur déclaration.
    pub(crate) const ALL: [CueKind; 18] = [
        Self::Joined,
        Self::Left,
        Self::Mention,
        Self::MovedIn,
        Self::MovedOut,
        Self::AdminMuted,
        Self::AdminUnmuted,
        Self::Removed,
        Self::Kicked,
        Self::Banned,
        Self::ShareStarted,
        Self::ShareStoppedByAdmin,
        Self::Promoted,
        Self::Demoted,
        Self::MicMuted,
        Self::MicUnmuted,
        Self::Deafened,
        Self::Undeafened,
    ];

    /// Rang dans [`Self::ALL`].
    fn index(self) -> usize {
        self as usize
    }

    /// Le son est-il joué casque coupé (F138) ? Seul « Casque coupé ».
    pub(crate) fn plays_when_deafened(self) -> bool {
        self == Self::Deafened
    }

    /// Notes de la mélodie, en Hz.
    fn melody(self) -> &'static [f32] {
        match self {
            Self::Joined => &[D5, A5],
            Self::Left => &[A5, D5],
            Self::Mention => &[A5, D6],
            Self::MovedIn => &[D5, FS5, A5],
            Self::MovedOut => &[A5, FS5, D5],
            Self::AdminMuted => &[E5, A4],
            Self::AdminUnmuted => &[A4, E5],
            Self::Removed => &[A5, A5, D5],
            Self::Kicked => &[D6, A5, D5],
            Self::Banned => &[A4, A4, A4],
            Self::ShareStarted => &[E5, B5, E6],
            Self::ShareStoppedByAdmin => &[E6, B5, E5],
            Self::Promoted => &[D5, A5, D6],
            Self::Demoted => &[D6, D6, A5],
            Self::MicMuted => &[G5, D5],
            Self::MicUnmuted => &[D5, G5],
            Self::Deafened => &[B5, E5],
            Self::Undeafened => &[E5, B5],
        }
    }
}

/// Échantillons par milliseconde, à 48 kHz.
const PER_MS: usize = SAMPLE_RATE as usize / 1000;

/// Durée de chaque note d'une mélodie de deux notes, en ms.
const NOTE_MS: usize = 70;

/// Silence entre deux notes d'une mélodie de deux notes, en ms.
const GAP_MS: usize = 15;

/// Durée de chaque note d'une mélodie de trois notes, en ms : même durée
/// totale qu'avec deux notes.
const SHORT_NOTE_MS: usize = 45;

/// Silence entre deux notes d'une mélodie de trois notes, en ms.
const SHORT_GAP_MS: usize = 10;

/// Montée au début d'une note, en ms : évite le clic d'attaque.
const ATTACK_MS: usize = 5;

/// Extinction à la fin d'une note, en ms.
const RELEASE_MS: usize = 30;

/// Notes utilisées, en Hz (gamme tempérée, la 4 à 440 Hz).
const A4: f32 = 440.0;
const D5: f32 = 587.33;
const E5: f32 = 659.26;
const FS5: f32 = 739.99;
const G5: f32 = 783.99;
const A5: f32 = 880.0;
const B5: f32 = 987.77;
const D6: f32 = 1174.66;
const E6: f32 = 1318.51;

/// Crête d'un son à 100 % : sous le coude du limiteur, il passe intact
/// quand personne ne parle.
const PEAK: f32 = 0.5;

/// Longueur d'un son, en échantillons à 48 kHz (155 ms), quel qu'il soit.
pub(crate) const CUE_SAMPLES: usize = (2 * NOTE_MS + GAP_MS) * PER_MS;

/// Formes d'onde de tous les sons, calculées une fois, rangées dans
/// l'ordre de [`CueKind::ALL`].
struct CueBank {
    waveforms: Box<[Box<[f32]>]>,
}

impl CueBank {
    fn new() -> Self {
        Self {
            waveforms: CueKind::ALL.into_iter().map(waveform).collect(),
        }
    }

    fn samples(&self, kind: CueKind) -> &[f32] {
        self.waveforms
            .get(kind.index())
            .map(|samples| &samples[..])
            .unwrap_or_default()
    }
}

/// Forme d'onde d'un son, à 48 kHz, crête [`PEAK`], longue de
/// [`CUE_SAMPLES`].
pub(crate) fn waveform(kind: CueKind) -> Box<[f32]> {
    let melody = kind.melody();
    let (note_ms, gap_ms) = match melody.len() {
        2 => (NOTE_MS, GAP_MS),
        _ => (SHORT_NOTE_MS, SHORT_GAP_MS),
    };
    let mut samples = Vec::with_capacity(CUE_SAMPLES);
    for (rank, frequency) in melody.iter().enumerate() {
        if rank > 0 {
            samples.extend(std::iter::repeat_n(0.0, gap_ms * PER_MS));
        }
        samples.extend(note(*frequency, note_ms * PER_MS));
    }
    samples.resize(CUE_SAMPLES, 0.0);
    samples.into_boxed_slice()
}

/// Une note de `len` échantillons : fondamentale et deux harmoniques
/// (timbre plus doux qu'un sinus pur), sous une enveloppe montée puis
/// extinction.
fn note(frequency: f32, len: usize) -> impl Iterator<Item = f32> {
    (0..len).map(move |index| {
        let attack = index as f32 / (ATTACK_MS * PER_MS) as f32;
        let release = (len - 1 - index) as f32 / (RELEASE_MS * PER_MS) as f32;
        let envelope = attack.min(release).min(1.0);
        let phase = TAU * frequency * index as f32 / SAMPLE_RATE as f32;
        let timbre = (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) / 1.75;
        PEAK * envelope * timbre
    })
}

/// Lecteur des sons, tenu par la chaîne de réception. Il n'alloue qu'à sa
/// création.
pub(crate) struct CuePlayer {
    bank: CueBank,
    enabled: Toggle,
    volume: CueVolume,
    /// Son en cours et position dans sa forme d'onde.
    playing: Option<(CueKind, usize)>,
}

impl CuePlayer {
    pub(crate) fn new(enabled: Toggle, volume: CueVolume) -> Self {
        Self {
            bank: CueBank::new(),
            enabled,
            volume,
            playing: None,
        }
    }

    /// Case « Sons d'interface » (F60) ; décochée, le son en cours se tait.
    pub(crate) fn set_enabled(&mut self, enabled: Toggle) {
        self.enabled = enabled;
        if enabled == Toggle::Off {
            self.stop();
        }
    }

    /// Volume des sons (F60).
    pub(crate) fn set_volume(&mut self, volume: CueVolume) {
        self.volume = volume;
    }

    /// Lance un son depuis son début ; il remplace celui en cours. Rien si
    /// les sons sont coupés.
    pub(crate) fn start(&mut self, kind: CueKind) {
        match self.enabled {
            Toggle::On => self.playing = Some((kind, 0)),
            Toggle::Off => {}
        }
    }

    /// Interrompt le son en cours.
    pub(crate) fn stop(&mut self) {
        self.playing = None;
    }

    /// Casque coupé (F138) : le son en cours se tait, sauf « Casque coupé »
    /// lui-même, qui passe en entier.
    pub(crate) fn deafen(&mut self) {
        if self
            .playing
            .is_some_and(|(kind, _)| !kind.plays_when_deafened())
        {
            self.stop();
        }
    }

    /// Un son est-il en cours ?
    pub(crate) fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Ajoute au mixage la suite du son en cours, à son volume.
    pub(crate) fn add_to(&mut self, mix: &mut [f32]) {
        let Some((kind, position)) = self.playing else {
            return;
        };
        let samples = self.bank.samples(kind);
        let rest = samples.get(position..).unwrap_or_default();
        let factor = self.volume.factor();
        for (out, sample) in mix.iter_mut().zip(rest) {
            *out += sample * factor;
        }
        let next = position + mix.len();
        self.playing = (next < samples.len()).then_some((kind, next));
    }
}

#[cfg(test)]
mod tests;
