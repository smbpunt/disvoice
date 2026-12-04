//! Réduction de bruit (F126) : un niveau choisi (« Désactivée »,
//! « Standard » et, avec la feature `deepfilter`, « Avancée ») et des
//! réducteurs derrière le trait [`Denoiser`]. Elle tourne dans le thread de
//! traitement, jamais dans le rappel du micro : après l'annulation d'écho,
//! avant la détection de voix.
//!
//! Changer de niveau en cours d'appel ne coupe rien : le réducteur
//! « Avancée » se construit et tourne sur un thread à lui (RNNoise filtre
//! pendant sa construction, puis pendant 30 ms d'amorçage), et le passage
//! d'un réducteur à l'autre se fait par un fondu enchaîné sur un bloc de
//! 10 ms, sans saut du signal. Un réducteur « Avancée » quitté est rendu ;
//! le suivant repart d'un état neuf.
//!
//! « Avancée » retarde le signal de 30 ms, RNNoise non : le fondu mélange
//! donc, pendant 10 ms, deux signaux décalés de 30 ms. En entrant dans
//! « Avancée », les 30 dernières ms sont rejouées ; en la quittant, elles
//! sont sautées. Aligner les deux pendant le fondu ne servirait à rien :
//! retarder RNNoise de 30 ms au seul bloc du fondu créerait le même saut
//! juste avant lui. Le fondu évite tout claquement (aucune discontinuité) ;
//! il reste, une fois par changement, 10 ms de signal brouillé, inaudible
//! dans la parole.

#[cfg(feature = "deepfilter")]
mod deepfilter;
#[cfg(test)]
pub(crate) mod fakes;
#[cfg(feature = "deepfilter")]
mod hosted;
mod rnnoise;

use super::BLOCK_SAMPLES;
use super::settings::NoiseReduction;
#[cfg(feature = "deepfilter")]
pub use deepfilter::{DeepFilter, HostedDeepFilter};
#[cfg(all(test, feature = "deepfilter"))]
pub(crate) use hosted::{Build, REPLY_TIMEOUT};
use rnnoise::Rnnoise;

/// Réducteur de bruit sur des blocs de 10 ms à 48 kHz. Pas forcément
/// `Send` : DeepFilterNet ne l'est pas et reste sur son thread.
pub(crate) trait Denoiser {
    /// Débruite un bloc en place, sans allouer (sauf DeepFilterNet : libDF
    /// alloue, hors de tout rappel audio).
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]);
}

/// État de la réduction de bruit, pour l'interface (F126).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseStatus {
    /// Le niveau choisi est appliqué, ou en préparation.
    #[default]
    AsChosen,
    /// « Avancée » est choisie mais indisponible sur cette machine
    /// (construction en échec, réducteur trop lent ou arrêté) : « Standard »
    /// est appliqué jusqu'au prochain choix de niveau. Jamais publié sans
    /// la feature `deepfilter`, où « Avancée » n'existe pas.
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    AdvancedUnavailable,
}

/// Étage de réduction de bruit de la chaîne d'émission.
pub(crate) struct NoiseStage {
    /// Niveau choisi.
    level: NoiseReduction,
    /// Niveau appliqué au dernier bloc : « Standard » tant que « Avancée »
    /// se prépare ou si elle est indisponible.
    active: NoiseReduction,
    standard: Box<dyn Denoiser + Send>,
    #[cfg(feature = "deepfilter")]
    advanced: Advanced,
}

/// Réducteur « Avancée » et sa construction.
#[cfg(feature = "deepfilter")]
struct Advanced {
    build: hosted::Build,
    slot: hosted::Slot,
    /// Attente maximale d'une réponse ([`hosted::REPLY_TIMEOUT`]).
    reply_timeout: std::time::Duration,
    /// Blocs d'amorçage déjà passés au réducteur prêt.
    fed: usize,
}

/// Blocs d'amorçage de « Avancée » : son retard (30 ms) en blocs de 10 ms.
#[cfg(feature = "deepfilter")]
const WARMUP_BLOCKS: usize = 3;

impl NoiseStage {
    /// Étage RNNoise (et DeepFilterNet avec la feature) au niveau donné.
    pub(crate) fn new(level: NoiseReduction) -> Self {
        Self::with(
            level,
            Box::new(Rnnoise::new()),
            #[cfg(feature = "deepfilter")]
            std::sync::Arc::new(deepfilter::build),
            #[cfg(feature = "deepfilter")]
            hosted::REPLY_TIMEOUT,
        )
    }

    /// Étage aux réducteurs donnés (tests) ; « Avancée » est abandonnée si
    /// elle ne répond pas en `reply_timeout`.
    pub(crate) fn with(
        level: NoiseReduction,
        standard: Box<dyn Denoiser + Send>,
        #[cfg(feature = "deepfilter")] build: hosted::Build,
        #[cfg(feature = "deepfilter")] reply_timeout: std::time::Duration,
    ) -> Self {
        let mut stage = Self {
            level: NoiseReduction::Off,
            active: NoiseReduction::Off,
            standard,
            #[cfg(feature = "deepfilter")]
            advanced: Advanced {
                build,
                slot: hosted::Slot::Empty,
                reply_timeout,
                fed: 0,
            },
        };
        stage.set(level);
        // Pas de fondu au premier bloc : on part directement du niveau
        // applicable (« Standard » si « Avancée » n'est pas encore prête).
        stage.active = stage.target();
        stage
    }

    /// Change de niveau ; « Avancée » nouvellement choisie commence à se
    /// construire, sans attendre. Indisponible, elle n'est réessayée qu'à
    /// un nouveau choix (quitter le niveau rend l'emplacement).
    pub(crate) fn set(&mut self, level: NoiseReduction) {
        #[cfg(feature = "deepfilter")]
        if level == NoiseReduction::Advanced && self.level != level {
            let advanced = &mut self.advanced;
            advanced
                .slot
                .request(&advanced.build, advanced.reply_timeout);
        }
        self.level = level;
    }

    /// État pour l'interface.
    pub(crate) fn status(&self) -> NoiseStatus {
        #[cfg(feature = "deepfilter")]
        if self.level == NoiseReduction::Advanced && self.advanced.slot.is_unavailable() {
            return NoiseStatus::AdvancedUnavailable;
        }
        NoiseStatus::AsChosen
    }

    /// Débruite un bloc en place au niveau choisi ; au premier bloc d'un
    /// nouveau niveau, fondu enchaîné depuis l'ancien. Chaque bloc passe une
    /// seule fois par chaque réducteur.
    pub(crate) fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        let input = *block;
        #[cfg(feature = "deepfilter")]
        self.advanced.slot.poll();
        let mut target = self.target();
        if !self.run(target, block) {
            // « Avancée » perdue à ce bloc : RNNoise le prend, sans fondu
            // depuis un réducteur qui ne répond plus.
            self.standard.denoise(block);
            target = NoiseReduction::Standard;
            self.active = target;
        }
        if target != self.active {
            let mut previous = input;
            if self.run(self.active, &mut previous) {
                crossfade(&previous, block);
            }
            self.active = target;
        }
        #[cfg(feature = "deepfilter")]
        self.warm_up(target, &input);
        self.release_unused();
    }

    /// Niveau appliqué au dernier bloc.
    #[cfg(test)]
    pub(crate) fn applied(&self) -> NoiseReduction {
        self.active
    }

    /// Le réducteur « Avancée » est-il construit (tests) ?
    #[cfg(all(test, feature = "deepfilter"))]
    pub(crate) fn advanced_ready(&mut self) -> bool {
        self.advanced.slot.poll();
        self.advanced.slot.is_ready()
    }

    /// Niveau à appliquer à ce bloc : « Standard » tant que le réducteur
    /// « Avancée » n'est pas prêt et amorcé.
    fn target(&self) -> NoiseReduction {
        match self.level {
            NoiseReduction::Off => NoiseReduction::Off,
            NoiseReduction::Standard => NoiseReduction::Standard,
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => {
                if self.advanced.slot.is_ready() && self.advanced.fed >= WARMUP_BLOCKS {
                    NoiseReduction::Advanced
                } else {
                    NoiseReduction::Standard
                }
            }
        }
    }

    /// Passe le bloc au réducteur du niveau ; `false` si « Avancée » ne
    /// l'a pas traité (réducteur perdu : bloc laissé tel quel).
    fn run(&mut self, level: NoiseReduction, block: &mut [f32; BLOCK_SAMPLES]) -> bool {
        match level {
            NoiseReduction::Off => true,
            NoiseReduction::Standard => {
                self.standard.denoise(block);
                true
            }
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.advanced.slot.denoise(block),
        }
    }

    /// Réducteur « Avancée » prêt mais pas encore amorcé : il reçoit le
    /// bloc que RNNoise vient de traiter (sa sortie est jetée), pour que
    /// ses 30 ms de retard soient remplies de vrai signal quand il prend le
    /// relais, au bloc suivant le dernier bloc d'amorçage.
    #[cfg(feature = "deepfilter")]
    fn warm_up(&mut self, target: NoiseReduction, input: &[f32; BLOCK_SAMPLES]) {
        let advanced = &mut self.advanced;
        if !advanced.slot.is_ready() {
            advanced.fed = 0;
        } else if self.level == NoiseReduction::Advanced
            && target != NoiseReduction::Advanced
            && advanced.fed < WARMUP_BLOCKS
            && advanced.slot.denoise(&mut input.clone())
        {
            advanced.fed += 1;
        }
    }

    /// « Avancée » quittée (fondu compris) : son réducteur est rendu.
    fn release_unused(&mut self) {
        #[cfg(feature = "deepfilter")]
        if self.level != NoiseReduction::Advanced && self.active != NoiseReduction::Advanced {
            self.advanced.slot.release();
        }
    }
}

/// Fondu enchaîné sur un bloc : `previous` s'efface pendant que `block`
/// monte, linéairement ; le dernier échantillon est celui de `block`.
fn crossfade(previous: &[f32; BLOCK_SAMPLES], block: &mut [f32; BLOCK_SAMPLES]) {
    for (index, (sample, old)) in block.iter_mut().zip(previous).enumerate() {
        let weight = (index + 1) as f32 / BLOCK_SAMPLES as f32;
        *sample = old * (1.0 - weight) + *sample * weight;
    }
}

#[cfg(test)]
mod tests;
