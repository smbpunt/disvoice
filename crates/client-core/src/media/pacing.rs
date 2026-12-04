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
pub enum KeyframeVerdict {
    /// Sous une demi-seconde de plafond : envoyée.
    Send,
    /// Entre une demi et une seconde de plafond : envoyée (elle passe si
    /// rien n'est en dette), mais le débit baisse.
    SendAndSlowDown,
    /// Plus d'une seconde de plafond : le serveur ne la relaierait jamais.
    /// Elle n'est pas envoyée, le débit baisse et une autre est demandée.
    Drop,
}

/// Débit d'un partage émis.
#[derive(Debug, Clone)]
pub struct Pacing {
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
    pub fn new(smoothness: Smoothness, cap: VideoBitrate) -> Self {
        Self {
            smoothness,
            cap,
            estimate_kbps: None,
            oversize_percent: 100,
            last_oversize: None,
        }
    }

    /// Nouveau plafond du serveur (`share_bitrate_changed`).
    pub fn set_cap(&mut self, cap: VideoBitrate) {
        self.cap = cap;
    }

    /// Estimation de la bande passante montante de la session, en kbit/s.
    pub fn set_estimate(&mut self, kbps: u32) {
        self.estimate_kbps = Some(kbps);
    }

    /// Débit et rythme à demander à l'encodeur à `now`.
    pub fn target(&mut self, now: Instant) -> EncoderTarget {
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
        let bitrate_kbps = (wanted.min(allowed) * self.oversize_percent / 100).max(1);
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
    pub fn keyframe_budget(&self) -> usize {
        self.second_of_cap() / 2
    }

    /// Décide du sort d'une image clé de `bytes` octets encodée à `now`.
    pub fn judge_keyframe(&mut self, bytes: usize, now: Instant) -> KeyframeVerdict {
        let verdict = if bytes <= self.keyframe_budget() {
            KeyframeVerdict::Send
        } else if bytes <= self.second_of_cap() {
            KeyframeVerdict::SendAndSlowDown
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
mod tests {
    use super::*;

    fn cap(kbps: u32) -> VideoBitrate {
        VideoBitrate::from_kbps(kbps).unwrap()
    }

    fn target(smoothness: Smoothness, cap_kbps: u32, estimate: Option<u32>) -> EncoderTarget {
        let mut pacing = Pacing::new(smoothness, cap(cap_kbps));
        if let Some(estimate) = estimate {
            pacing.set_estimate(estimate);
        }
        pacing.target(Instant::now())
    }

    #[test]
    fn nominal_bitrates_under_the_default_cap() {
        // 4 Mbit/s visés et 6 au plus à 30 images par seconde.
        let standard = target(Smoothness::Standard, 8_000, None);
        assert_eq!(
            standard,
            EncoderTarget {
                bitrate_kbps: 4_000,
                max_bitrate_kbps: 6_000,
                frame_rate: 30
            }
        );
        // 6 et 8 à 60, mais le plafond de 8 Mbit/s compte aussi le son et
        // garde une marge : la pointe est ramenée dessous.
        let fluid = target(Smoothness::Fluid, 8_000, None);
        assert_eq!(fluid.bitrate_kbps, 6_000);
        assert_eq!(fluid.max_bitrate_kbps, (8_000 - 128) * 85 / 100);
        assert_eq!(fluid.frame_rate, 60);
        let generous = target(Smoothness::Fluid, 20_000, Some(50_000));
        assert_eq!(generous.max_bitrate_kbps, 8_000);
    }

    #[test]
    fn a_weak_network_lowers_the_frame_rate_not_the_bitrate_floor() {
        // Estimation confortable : rien ne change.
        assert_eq!(
            target(Smoothness::Standard, 8_000, Some(20_000)).frame_rate,
            30
        );
        // 3 Mbit/s estimés : débit réduit, rythme encore plein.
        let reduced = target(Smoothness::Standard, 8_000, Some(3_000));
        assert_eq!(reduced.bitrate_kbps, 3_000 * 85 / 100 - 128);
        assert_eq!(reduced.max_bitrate_kbps, reduced.bitrate_kbps);
        assert_eq!(reduced.frame_rate, 30);
        // 1 Mbit/s : sous la moitié du débit visé, le rythme baisse.
        let weak = target(Smoothness::Standard, 8_000, Some(1_000));
        assert_eq!(weak.bitrate_kbps, 722);
        assert_eq!(weak.frame_rate, 30 * 722 * 2 / 4_000);
        // Effondrement : jamais sous 5 images par seconde.
        assert_eq!(target(Smoothness::Standard, 8_000, Some(100)).frame_rate, 5);
        assert_eq!(
            target(Smoothness::Standard, 8_000, Some(100)).bitrate_kbps,
            1
        );
    }

    #[test]
    fn the_server_cap_bounds_everything_and_follows_its_changes() {
        let mut pacing = Pacing::new(Smoothness::Standard, cap(1_000));
        let low = pacing.target(Instant::now());
        assert_eq!(low.bitrate_kbps, (1_000 - 128) * 85 / 100);
        assert!(low.frame_rate < 30);
        pacing.set_cap(cap(20_000));
        assert_eq!(pacing.target(Instant::now()).bitrate_kbps, 4_000);
    }

    #[test]
    fn keyframes_stay_under_half_a_second_of_cap() {
        let start = Instant::now();
        let mut pacing = Pacing::new(Smoothness::Standard, cap(8_000));
        // 8 000 kbit/s : une seconde vaut 1 Mo, la limite est 500 Ko.
        assert_eq!(pacing.keyframe_budget(), 500_000);
        assert_eq!(pacing.judge_keyframe(400_000, start), KeyframeVerdict::Send);
        assert_eq!(pacing.target(start).bitrate_kbps, 4_000);
        assert_eq!(
            pacing.judge_keyframe(700_000, start),
            KeyframeVerdict::SendAndSlowDown
        );
        let slowed = pacing.target(start).bitrate_kbps;
        assert_eq!(slowed, 4_000 * 70 / 100);
        assert_eq!(
            pacing.judge_keyframe(1_000_001, start),
            KeyframeVerdict::Drop
        );
        assert!(pacing.target(start).bitrate_kbps < slowed);
        for _ in 0..10 {
            pacing.judge_keyframe(2_000_000, start);
        }
        let floor = 4_000 * 30 / 100;
        assert_eq!(pacing.target(start).bitrate_kbps, floor);
        // Dix secondes sans image clé trop grosse : le débit revient.
        let later = start + OVERSIZE_RECOVERY;
        assert_eq!(pacing.target(later).bitrate_kbps, 4_000);
        // Au plafond minimal, la limite est de 62,5 Ko.
        assert_eq!(
            Pacing::new(Smoothness::Fluid, cap(1_000)).keyframe_budget(),
            62_500
        );
    }

    #[test]
    fn the_frame_gate_keeps_the_average_rate() {
        let mut gate = FrameGate::default();
        // Capture à 60 images par seconde, rythme visé 30 : une sur deux.
        let admitted = (0..60u32)
            .filter(|index| gate.admit(Duration::from_secs(1) * *index / 60, 30))
            .count();
        assert_eq!(admitted, 30);
        // Capture à 30 avec de la gigue, rythme visé 30 : toutes passent.
        let mut gate = FrameGate::default();
        let admitted = (0..30u64)
            .filter(|index| {
                let jitter = if index % 2 == 0 { 3 } else { 0 };
                gate.admit(Duration::from_millis(index * 1000 / 30 + jitter), 30)
            })
            .count();
        assert_eq!(admitted, 30);
        // Une pause de la capture ne provoque pas de rafale.
        assert!(gate.admit(Duration::from_secs(5), 30));
        assert!(!gate.admit(Duration::from_millis(5_010), 30));
    }
}
