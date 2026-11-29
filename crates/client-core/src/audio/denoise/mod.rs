//! Réduction de bruit (F126) : un niveau choisi (« Désactivée » ou
//! « Standard ») et un réducteur derrière le trait [`Denoiser`]. Elle tourne
//! dans le thread de traitement, jamais dans le rappel du micro : après
//! l'annulation d'écho, avant la détection de voix.

mod rnnoise;

use super::BLOCK_SAMPLES;
use super::settings::NoiseReduction;
use rnnoise::Rnnoise;

/// Réducteur de bruit sur des blocs de 10 ms à 48 kHz.
pub(crate) trait Denoiser: Send {
    /// Débruite un bloc en place, sans allouer.
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]);
}

/// Étage de réduction de bruit de la chaîne d'émission.
pub(crate) struct NoiseStage {
    level: NoiseReduction,
    denoiser: Box<dyn Denoiser>,
}

impl NoiseStage {
    /// Étage RNNoise au niveau donné.
    pub(crate) fn new(level: NoiseReduction) -> Self {
        Self::with(level, Box::new(Rnnoise::new()))
    }

    fn with(level: NoiseReduction, denoiser: Box<dyn Denoiser>) -> Self {
        Self { level, denoiser }
    }

    pub(crate) fn set(&mut self, level: NoiseReduction) {
        self.level = level;
    }

    /// Débruite un bloc en place ; ne fait rien si l'étage est désactivé.
    pub(crate) fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        match self.level {
            NoiseReduction::Off => {}
            NoiseReduction::Standard => self.denoiser.denoise(block),
        }
    }
}

/// Réducteur de test : divise le signal par deux, sans état.
#[cfg(test)]
struct HalvingDenoiser;

#[cfg(test)]
impl Denoiser for HalvingDenoiser {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for sample in block.iter_mut() {
            *sample *= 0.5;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_chooses_whether_the_denoiser_runs() {
        let mut stage = NoiseStage::with(NoiseReduction::Off, Box::new(HalvingDenoiser));
        let mut block = [0.4; BLOCK_SAMPLES];
        stage.process(&mut block);
        assert_eq!(block, [0.4; BLOCK_SAMPLES]);
        stage.set(NoiseReduction::Standard);
        stage.process(&mut block);
        assert_eq!(block, [0.2; BLOCK_SAMPLES]);
        stage.set(NoiseReduction::Off);
        stage.process(&mut block);
        assert_eq!(block, [0.2; BLOCK_SAMPLES]);
    }
}
