//! Tampon de gigue adaptatif d'un locuteur. Type pur : les instants
//! d'arrivée et de lecture sont donnés par l'appelant (horloge injectée).
//!
//! Les trames sont rangées par numéro (horodatage RTP / 960). La lecture
//! démarre quand le tampon couvre la cible, ou quand la plus ancienne trame
//! a attendu la cible ; la cible suit la gigue mesurée (étendue des temps de
//! transit sur les [`SLOTS`] dernières trames) entre 20 et 60 ms. Une trame manquante est rendue comme perdue
//! (masquage par le décodeur) ; un tampon vide repart en remplissage, ce qui
//! allonge le délai ; un excès durable (dérive d'horloge, gigue retombée)
//! fait sauter une trame. Mémoire bornée à [`SLOTS`] trames.

use std::sync::Arc;
use std::time::Duration;

/// Durée d'une trame.
pub(crate) const FRAME_DURATION: Duration = Duration::from_millis(20);

/// Trames gardées au plus (320 ms) ; au-delà, le flux est jugé discontinu.
pub(crate) const SLOTS: usize = 16;

/// Cible minimale et maximale, en trames (20 et 60 ms).
const MIN_TARGET: u64 = 1;
const MAX_TARGET: u64 = 3;

/// Retard, en trames, au-delà duquel une trame signale un nouveau flux
/// plutôt qu'un retardataire (1,28 s).
const RESTART_GAP: u64 = 4 * SLOTS as u64;

/// Lectures consécutives en excès avant de sauter une trame (200 ms).
const DRIFT_PATIENCE: u32 = 10;

const FRAME_MS: f64 = 20.0;

/// Ce que le lecteur doit jouer pendant les 20 ms suivantes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Playout {
    /// Une trame reçue, à décoder.
    Frame(Arc<[u8]>),
    /// Une trame manquante, à masquer.
    Lost,
    /// Rien : le locuteur se tait ou le tampon se remplit.
    Idle,
}

#[derive(Debug, Clone)]
struct Slot {
    index: u64,
    payload: Arc<[u8]>,
    arrival: Duration,
}

/// Tampon de gigue d'un locuteur.
#[derive(Debug)]
pub(crate) struct JitterBuffer {
    slots: [Option<Slot>; SLOTS],
    /// Prochaine trame à jouer ; `None` pendant le remplissage.
    next: Option<u64>,
    /// Dernière trame rendue (jouée, masquée ou sautée).
    played: Option<u64>,
    /// Temps de transit des dernières trames reçues, en ms (à une
    /// constante près : horloges de l'émetteur et du récepteur).
    transits: [f64; SLOTS],
    measured: usize,
    excess: u32,
}

impl JitterBuffer {
    pub(crate) fn new() -> Self {
        Self {
            slots: [const { None }; SLOTS],
            next: None,
            played: None,
            transits: [0.0; SLOTS],
            measured: 0,
            excess: 0,
        }
    }

    /// Range une trame reçue à `arrival`. Les trames en retard (déjà jouées
    /// ou masquées) et les doublons sont ignorés.
    pub(crate) fn push(&mut self, index: u64, payload: Arc<[u8]>, arrival: Duration) {
        if self.is_discontinuous(index) {
            self.reset();
        }
        self.measure(index, arrival);
        if self.played.is_some_and(|played| index <= played) {
            return;
        }
        let slot = &mut self.slots[slot_of(index)];
        if slot.as_ref().is_some_and(|kept| kept.index >= index) {
            return;
        }
        *slot = Some(Slot {
            index,
            payload,
            arrival,
        });
    }

    /// Trame à jouer à l'instant `now`, appelée toutes les 20 ms.
    pub(crate) fn pop(&mut self, now: Duration) -> Playout {
        let Some(index) = self.next.or_else(|| self.start(now)) else {
            return Playout::Idle;
        };
        match self.take(index) {
            Some(payload) => {
                self.played = Some(index);
                self.next = Some(index + 1);
                self.correct_drift();
                Playout::Frame(payload)
            }
            None if self.newest().is_some() => {
                self.played = Some(index);
                self.next = Some(index + 1);
                Playout::Lost
            }
            None => {
                // Tampon vide : on comble 20 ms par masquage et on se remplit
                // à nouveau ; la trame attendue reste jouable si elle arrive.
                self.next = None;
                Playout::Lost
            }
        }
    }

    /// Délai visé, entre 20 et 60 ms selon la gigue mesurée.
    pub(crate) fn target_delay(&self) -> Duration {
        FRAME_DURATION * self.target_frames() as u32
    }

    /// Une trame plus la gigue, arrondi à la trame : de quoi absorber
    /// l'écart entre la trame la plus rapide et la plus lente.
    fn target_frames(&self) -> u64 {
        let frames = ((FRAME_MS + self.jitter_ms()) / FRAME_MS).round();
        (frames as u64).clamp(MIN_TARGET, MAX_TARGET)
    }

    /// Gigue mesurée : étendue des temps de transit récents, en ms.
    fn jitter_ms(&self) -> f64 {
        let recent = &self.transits[..self.measured.min(SLOTS)];
        let (min, max) = recent.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(min, max), &transit| (min.min(transit), max.max(transit)),
        );
        if recent.is_empty() { 0.0 } else { max - min }
    }

    /// Un saut en avant de plus de [`SLOTS`] trames (longue pause), ou en
    /// arrière de plus de [`RESTART_GAP`] (nouveau flux), repart de zéro ;
    /// un retard moindre est une trame retardataire, ignorée.
    fn is_discontinuous(&self, index: u64) -> bool {
        let expected = self
            .next
            .or(self.played.map(|played| played + 1))
            .or_else(|| self.oldest().map(|slot| slot.index));
        expected.is_some_and(|expected| {
            index >= expected + SLOTS as u64 || index + RESTART_GAP <= expected
        })
    }

    fn reset(&mut self) {
        self.slots = [const { None }; SLOTS];
        self.next = None;
        self.played = None;
        self.measured = 0;
        self.excess = 0;
    }

    /// Retient le temps de transit d'une trame.
    fn measure(&mut self, index: u64, arrival: Duration) {
        let transit = arrival.as_secs_f64() * 1000.0 - index as f64 * FRAME_MS;
        self.transits[self.measured % SLOTS] = transit;
        self.measured += 1;
    }

    /// Démarre la lecture si le tampon couvre la cible ou si la plus
    /// ancienne trame a assez attendu.
    fn start(&mut self, now: Duration) -> Option<u64> {
        let oldest = self.oldest()?;
        let (first, arrival) = (oldest.index, oldest.arrival);
        let newest = self.newest()?;
        let covered = newest - first + 1 >= self.target_frames();
        let waited = now.saturating_sub(arrival) >= self.target_delay();
        if !(covered || waited) {
            return None;
        }
        self.next = Some(first);
        self.next
    }

    /// Trop de trames d'avance pendant trop longtemps : on en saute une.
    fn correct_drift(&mut self) {
        let (Some(next), Some(newest)) = (self.next, self.newest()) else {
            self.excess = 0;
            return;
        };
        // Trames d'avance au-delà de la cible (la trame jouée compte pour une).
        if newest + 1 - next < self.target_frames() {
            self.excess = 0;
            return;
        }
        self.excess += 1;
        if self.excess >= DRIFT_PATIENCE {
            self.excess = 0;
            self.take(next);
            self.played = Some(next);
            self.next = Some(next + 1);
        }
    }

    fn take(&mut self, index: u64) -> Option<Arc<[u8]>> {
        let slot = &mut self.slots[slot_of(index)];
        if slot.as_ref().is_some_and(|kept| kept.index == index) {
            return slot.take().map(|kept| kept.payload);
        }
        None
    }

    fn oldest(&self) -> Option<&Slot> {
        self.slots.iter().flatten().min_by_key(|slot| slot.index)
    }

    fn newest(&self) -> Option<u64> {
        self.slots.iter().flatten().map(|slot| slot.index).max()
    }

    /// Trames d'avance sur la lecture.
    #[cfg(test)]
    fn buffered(&self) -> usize {
        self.slots.iter().flatten().count()
    }
}

fn slot_of(index: u64) -> usize {
    (index % SLOTS as u64) as usize
}

#[cfg(test)]
mod tests;
