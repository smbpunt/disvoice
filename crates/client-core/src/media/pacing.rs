//! Débit et rythme d'un partage émis (F121, F125), logique pure : selon le
//! mode choisi, le plafond du serveur et l'estimation de bande passante de
//! la session, combien de kbit/s et d'images par seconde demander à
//! l'encodeur. La résolution ne baisse jamais ici : quand le débit manque,
//! ce sont les images par seconde qui baissent (F121).
//!
//! Le serveur compte l'image et le son du partage dans le même plafond, et
//! n'y relaie jamais une image plus grosse qu'une seconde de plafond
//! (`docs/PROTOCOL.md`, « Débit ») : les images clés sont donc tenues sous
//! une demi-seconde de plafond, et une image clé trop grosse fait baisser le
//! débit demandé.

use std::time::{Duration, Instant};

use disvoice_protocol::VideoBitrate;

use super::frame::FrameSize;

/// Débit du son du partage, compté par le serveur dans le même plafond.
const SHARE_AUDIO_KBPS: u32 = 128;

/// Part du plafond (son déduit) laissée à l'encodeur : sa régulation
/// dépasse parfois la cible.
const CAP_HEADROOM_PERCENT: u32 = 85;

/// Part de l'estimation de bande passante laissée à l'image : l'estimation
/// compte aussi le son, les en-têtes RTP et les renvois.
const ESTIMATE_SHARE_PERCENT: u32 = 85;

/// Rythme minimal : en dessous, le partage n'est plus regardable, mieux
/// vaut une image floue qu'aucune.
const MIN_FRAME_RATE: u32 = 5;

/// Débit minimal demandé à l'encodeur, en kbit/s. À 5 images par seconde,
/// cela laisse 50 kbit par image : un écran 1080p qui change peu (texte,
/// fenêtres) reste lisible, alors qu'en dessous un encodeur matériel ne
/// tient plus sa cible ou rend des images illisibles. Il reste sous le plus
/// bas plafond du serveur une fois le son et la marge déduits (1 000 kbit/s
/// donnent 741 kbit/s) : seule une estimation de bande passante plus basse
/// est dépassée, et mieux vaut alors une image floue qu'aucune.
const MIN_BITRATE_KBPS: u32 = 250;

/// Estimation de bande passante retenue au plus, en kbit/s (1 Gbit/s) :
/// bien au-delà du plus haut plafond du serveur (20 000 kbit/s), elle borne
/// une valeur venue du réseau avant tout calcul.
const MAX_ESTIMATE_KBPS: u32 = 1_000_000;

/// Réduction du débit à chaque image clé trop grosse, en pourcentage.
const OVERSIZE_STEP_PERCENT: u32 = 70;

/// Réduction maximale cumulée, en pourcentage du débit permis.
const OVERSIZE_FLOOR_PERCENT: u32 = 30;

/// Délai sans image clé trop grosse après lequel le débit revient.
const OVERSIZE_RECOVERY: Duration = Duration::from_secs(10);

/// Rythme du partage (F121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Smoothness {
    /// 30 images par seconde, par défaut.
    #[default]
    Standard,
    /// « Fluide » : 60 images par seconde, avec un encodeur matériel.
    Fluid,
}

impl Smoothness {
    /// Images par seconde visées.
    pub fn frame_rate(self) -> u32 {
        match self {
            Self::Standard => 30,
            Self::Fluid => 60,
        }
    }

    /// Débit visé et débit de pointe, en kbit/s : 4 et 6 Mbit/s à 30
    /// images par seconde, 6 et 8 à 60.
    fn bitrates(self) -> (u32, u32) {
        match self {
            Self::Standard => (4_000, 6_000),
            Self::Fluid => (6_000, 8_000),
        }
    }
}

/// Résolution du partage (F121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Definition {
    /// Jusqu'à 1080p, par défaut.
    #[default]
    FullHd,
    /// « Source » : jusqu'à 1440p.
    Source,
}

impl Definition {
    /// Taille maximale des images capturées.
    pub fn max_size(self) -> FrameSize {
        match self {
            Self::FullHd => FrameSize::FULL_HD,
            Self::Source => FrameSize::QUAD_HD,
        }
    }
}

/// Qualité choisie par le partageur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShareQuality {
    /// Résolution maximale.
    pub definition: Definition,
    /// Rythme visé.
    pub smoothness: Smoothness,
}

/// Ce que l'on demande à l'encodeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderTarget {
    /// Débit moyen visé, en kbit/s.
    pub bitrate_kbps: u32,
    /// Débit de pointe toléré, en kbit/s.
    pub max_bitrate_kbps: u32,
    /// Images par seconde.
    pub frame_rate: u32,
}

/// Sort d'une image clé encodée, selon sa taille.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyframeVerdict {
    /// Sous une demi-seconde de plafond : envoyée.
    Send,
    /// Entre une demi et une seconde de plafond : envoyée (elle passe si
    /// rien n'est en dette), mais le débit baisse.
    SendAndSlowDown,
    /// Plus d'une seconde de plafond : le serveur ne la relaierait jamais.
    /// Elle n'est pas envoyée, le débit baisse et une autre est demandée.
    Drop,
    /// Plus d'une seconde de plafond alors que le débit est déjà au plus
    /// bas : le partage ne peut pas partir à ce plafond. Elle n'est pas
    /// envoyée ; une autre est demandée, au cas où l'image change ou le
    /// plafond monte.
    Unsendable,
}

/// Débit d'un partage émis.
#[derive(Debug, Clone)]
pub(crate) struct Pacing {
    smoothness: Smoothness,
    cap: VideoBitrate,
    estimate_kbps: Option<u32>,
    /// Débit permis après des images clés trop grosses, en pourcentage.
    oversize_percent: u32,
    last_oversize: Option<Instant>,
}

impl Pacing {
    /// Débit d'un partage au rythme `smoothness`, sous le plafond `cap` du
    /// serveur, sans estimation encore.
    pub(crate) fn new(smoothness: Smoothness, cap: VideoBitrate) -> Self {
        Self {
            smoothness,
            cap,
            estimate_kbps: None,
            oversize_percent: 100,
            last_oversize: None,
        }
    }

    /// Nouveau plafond du serveur (`share_bitrate_changed`).
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate) {
        self.cap = cap;
    }

    /// Estimation de la bande passante montante de la session, en kbit/s,
    /// bornée : elle vient du réseau.
    pub(crate) fn set_estimate(&mut self, kbps: u32) {
        self.estimate_kbps = Some(kbps.min(MAX_ESTIMATE_KBPS));
    }

    /// Débit et rythme à demander à l'encodeur à `now`.
    pub(crate) fn target(&mut self, now: Instant) -> EncoderTarget {
        if self
            .last_oversize
            .is_some_and(|at| now.saturating_duration_since(at) >= OVERSIZE_RECOVERY)
        {
            self.oversize_percent = 100;
            self.last_oversize = None;
        }
        let (wanted, peak) = self.smoothness.bitrates();
        let cap = self.cap.kbps().saturating_sub(SHARE_AUDIO_KBPS) * CAP_HEADROOM_PERCENT / 100;
        let estimate = self.estimate_kbps.map_or(u32::MAX, |estimate| {
            (estimate * ESTIMATE_SHARE_PERCENT / 100).saturating_sub(SHARE_AUDIO_KBPS)
        });
        let allowed = cap.min(estimate);
        // Une image clé trop grosse réduit le débit effectivement demandé,
        // même sous le plafond.
        let bitrate_kbps =
            (wanted.min(allowed) * self.oversize_percent / 100).max(MIN_BITRATE_KBPS);
        let max_bitrate_kbps = (peak.min(allowed) * self.oversize_percent / 100).max(bitrate_kbps);
        // Sous la moitié du débit visé, les images par seconde baissent
        // d'autant, jamais la résolution.
        let full = self.smoothness.frame_rate();
        let frame_rate = (u64::from(full) * u64::from(bitrate_kbps) * 2 / u64::from(wanted))
            .clamp(u64::from(MIN_FRAME_RATE), u64::from(full)) as u32;
        EncoderTarget {
            bitrate_kbps,
            max_bitrate_kbps,
            frame_rate,
        }
    }

    /// Taille maximale d'une image clé : une demi-seconde de plafond.
    pub(crate) fn keyframe_budget(&self) -> usize {
        self.second_of_cap() / 2
    }

    /// Décide du sort d'une image clé de `bytes` octets encodée à `now`.
    pub(crate) fn judge_keyframe(&mut self, bytes: usize, now: Instant) -> KeyframeVerdict {
        let verdict = if bytes <= self.keyframe_budget() {
            KeyframeVerdict::Send
        } else if bytes <= self.second_of_cap() {
            KeyframeVerdict::SendAndSlowDown
        } else if self.oversize_percent <= OVERSIZE_FLOOR_PERCENT {
            KeyframeVerdict::Unsendable
        } else {
            KeyframeVerdict::Drop
        };
        if verdict != KeyframeVerdict::Send {
            self.oversize_percent =
                (self.oversize_percent * OVERSIZE_STEP_PERCENT / 100).max(OVERSIZE_FLOOR_PERCENT);
            self.last_oversize = Some(now);
        }
        verdict
    }

    /// Octets d'une seconde de plafond.
    fn second_of_cap(&self) -> usize {
        self.cap.kbps() as usize * 1000 / 8
    }
}

/// Tri des images capturées selon le rythme visé : une source peut livrer
/// plus d'images que l'encodeur n'en doit recevoir (réseau faible).
#[derive(Debug, Clone, Default)]
pub(crate) struct FrameGate {
    next: Option<Duration>,
}

impl FrameGate {
    /// L'image capturée à `timestamp` est-elle à encoder au rythme
    /// `frame_rate` ? Une image qui arrive un peu tôt passe (gigue de la
    /// capture) : on garde le rythme moyen, sans dériver.
    pub(crate) fn admit(&mut self, timestamp: Duration, frame_rate: u32) -> bool {
        let interval = Duration::from_secs(1) / frame_rate.max(1);
        let slack = interval / 4;
        match self.next {
            Some(next) if timestamp + slack < next => false,
            Some(next) if timestamp < next + interval => {
                self.next = Some(next + interval);
                true
            }
            // Première image, ou retard d'au moins une image : on repart
            // de celle-ci.
            _ => {
                self.next = Some(timestamp + interval);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests;
