//! Sons d'interface (F58, F59, F115) : trois courtes formes d'onde
//! générées dans le code (aucun fichier audio), calculées une fois à la
//! création du moteur, puis ajoutées au mixage local par le thread de
//! traitement. Elles ne passent jamais par l'encodeur : rien n'est envoyé
//! aux autres. Hors du vocal, le son de mention est joué seul (voir
//! `cue_output`).

use std::f32::consts::TAU;

use super::SAMPLE_RATE;
use super::settings::{CueVolume, Toggle};

/// Son d'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CueKind {
    /// Arrivée dans le canal : deux notes montantes.
    Joined,
    /// Départ du canal : deux notes descendantes.
    Left,
    /// Message qui me mentionne (F115) : deux notes aiguës montantes.
    Mention,
}

/// Échantillons par milliseconde, à 48 kHz.
const PER_MS: usize = SAMPLE_RATE as usize / 1000;

/// Durée de chaque note, en ms.
const NOTE_MS: usize = 70;

/// Silence entre les deux notes, en ms.
const GAP_MS: usize = 15;

/// Montée au début d'une note, en ms : évite le clic d'attaque.
const ATTACK_MS: usize = 5;

/// Extinction à la fin d'une note, en ms.
const RELEASE_MS: usize = 30;

/// Note grave (ré 5) et note aiguë (la 5), en Hz.
const LOW_HZ: f32 = 587.33;
const HIGH_HZ: f32 = 880.0;

/// Note la plus aiguë (ré 6), en Hz, propre au son de mention.
const TOP_HZ: f32 = 1174.66;

/// Crête d'un son à 100 % : sous le coude du limiteur, il passe intact
/// quand personne ne parle.
const PEAK: f32 = 0.5;

/// Longueur d'un son, en échantillons à 48 kHz (155 ms).
pub(crate) const CUE_SAMPLES: usize = (2 * NOTE_MS + GAP_MS) * PER_MS;

/// Formes d'onde des trois sons, calculées une fois.
struct CueBank {
    joined: Box<[f32]>,
    left: Box<[f32]>,
    mention: Box<[f32]>,
}

impl CueBank {
    fn new() -> Self {
        Self {
            joined: waveform(CueKind::Joined),
            left: waveform(CueKind::Left),
            mention: waveform(CueKind::Mention),
        }
    }

    fn samples(&self, kind: CueKind) -> &[f32] {
        match kind {
            CueKind::Joined => &self.joined,
            CueKind::Left => &self.left,
            CueKind::Mention => &self.mention,
        }
    }
}

/// Forme d'onde d'un son, à 48 kHz, crête [`PEAK`].
pub(crate) fn waveform(kind: CueKind) -> Box<[f32]> {
    let (first, second) = match kind {
        CueKind::Joined => (LOW_HZ, HIGH_HZ),
        CueKind::Left => (HIGH_HZ, LOW_HZ),
        CueKind::Mention => (HIGH_HZ, TOP_HZ),
    };
    let gap = std::iter::repeat_n(0.0, GAP_MS * PER_MS);
    let mut samples = Vec::with_capacity(CUE_SAMPLES);
    samples.extend(note(first).chain(gap).chain(note(second)));
    samples.into_boxed_slice()
}

/// Une note : fondamentale et deux harmoniques (timbre plus doux qu'un
/// sinus pur), sous une enveloppe montée puis extinction.
fn note(frequency: f32) -> impl Iterator<Item = f32> {
    let len = NOTE_MS * PER_MS;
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
mod tests {
    use super::*;
    use crate::audio::FRAME_SAMPLES;
    use crate::audio::test_signals::{rising_zero_crossings, rms};

    /// Joue un son entier par trames de 20 ms.
    fn play(player: &mut CuePlayer) -> Vec<f32> {
        let mut output = Vec::new();
        while player.is_playing() {
            let mut frame = [0.0; FRAME_SAMPLES];
            player.add_to(&mut frame);
            output.extend_from_slice(&frame);
        }
        output
    }

    #[test]
    fn waveforms_are_bounded_short_and_distinct() {
        let (joined, left) = (waveform(CueKind::Joined), waveform(CueKind::Left));
        let mention = waveform(CueKind::Mention);
        for samples in [&joined, &left, &mention] {
            assert_eq!(samples.len(), CUE_SAMPLES);
            assert_eq!(CUE_SAMPLES, 155 * 48);
            assert!(samples.iter().all(|sample| sample.abs() <= PEAK));
            assert!(rms(samples) > 0.15, "{}", rms(samples));
            // Sans clic : le son part et finit au silence.
            assert_eq!(samples[0], 0.0);
            assert!(samples[CUE_SAMPLES - 1].abs() < 1e-3);
        }
        // Entrée : grave puis aigu ; sortie : l'inverse.
        let note = NOTE_MS * PER_MS;
        let low = rising_zero_crossings(&joined[..note]);
        let high = rising_zero_crossings(&joined[CUE_SAMPLES - note..]);
        assert!(low < high, "{low} / {high}");
        assert_eq!(rising_zero_crossings(&left[..note]), high);
        assert_ne!(joined, left);
        // F115 : la mention commence là où l'arrivée finit, et monte plus haut.
        assert_eq!(rising_zero_crossings(&mention[..note]), high);
        let top = rising_zero_crossings(&mention[CUE_SAMPLES - note..]);
        assert!(top > high, "{top} / {high}");
    }

    #[test]
    fn a_cue_is_played_once_in_full_at_its_volume() {
        let volume = CueVolume::from_percent(40).unwrap();
        let mut player = CuePlayer::new(Toggle::On, volume);
        assert!(play(&mut player).is_empty());
        player.start(CueKind::Left);
        let output = play(&mut player);
        let expected = waveform(CueKind::Left);
        assert!(output.len() >= CUE_SAMPLES && output.len() < CUE_SAMPLES + FRAME_SAMPLES);
        for (played, sample) in output.iter().zip(expected.iter()) {
            assert!((played - sample * 0.4).abs() < 1e-6);
        }
        assert!(output[CUE_SAMPLES..].iter().all(|sample| *sample == 0.0));
        assert!(play(&mut player).is_empty());
    }

    #[test]
    fn nothing_is_played_when_cues_are_off() {
        let mut player = CuePlayer::new(Toggle::Off, CueVolume::default());
        player.start(CueKind::Joined);
        assert!(!player.is_playing());
        player.set_enabled(Toggle::On);
        player.start(CueKind::Joined);
        assert!(player.is_playing());
        player.set_enabled(Toggle::Off);
        assert!(!player.is_playing());
    }
}
