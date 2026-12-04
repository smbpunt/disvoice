//! Réduction de bruit « Avancée » (F126) : DeepFilterNet 3 par libDF, modèle
//! embarqué dans le binaire, inférence par `tract` (Rust pur).
//!
//! Le modèle travaille par pas de 480 échantillons à 48 kHz, exactement nos
//! blocs de 10 ms : un bloc entre, un bloc sort, sans tampon intermédiaire.
//! Il retarde le signal de `fft_size - hop_size + lookahead × hop_size`
//! échantillons (960 − 480 + 2 × 480 = 1440, soit 30 ms).
//!
//! libDF alloue à chaque bloc et son état n'est pas `Send` : dans le client,
//! ce réducteur est construit, utilisé et libéré sur un thread à lui (voir
//! `hosted`), jamais dans un rappel audio. Sa construction (décompression et
//! optimisation du modèle) y prend le temps qu'il faut.

use df::tract::{DfParams, DfTract, RuntimeParams};
use tract_onnx::prelude::tract_ndarray::Array2;

use super::Denoiser;
use crate::audio::{AudioError, BLOCK_SAMPLES, SAMPLE_RATE};

/// Réducteur DeepFilterNet 3 sur des blocs de 10 ms à 48 kHz.
///
/// Public pour le banc de mesure (`src/bin/deepfilter_bench.rs`) : le
/// client ne s'en sert qu'à travers le niveau
/// [`NoiseReduction::Advanced`](crate::NoiseReduction::Advanced).
pub struct DeepFilter {
    model: DfTract,
    noisy: Array2<f32>,
    enhanced: Array2<f32>,
    /// Une erreur de libDF a déjà été signalée : on ne la répète pas à
    /// chaque bloc.
    failed: bool,
}

impl DeepFilter {
    /// Charge le modèle embarqué. Lent (plusieurs dizaines de ms) : à
    /// appeler hors du chemin audio.
    pub fn new() -> Result<Self, AudioError> {
        // Modèle DeepFilterNet 3 embarqué (feature `default-model` de libDF),
        // un canal, sans post-filtre, atténuation non bornée.
        let model = DfTract::new(DfParams::default(), &RuntimeParams::default())
            .map_err(AudioError::denoise)?;
        if model.hop_size != BLOCK_SAMPLES || model.sr != SAMPLE_RATE as usize {
            return Err(AudioError::denoise(format!(
                "modèle à {} Hz par pas de {} échantillons, attendu {SAMPLE_RATE} Hz par {BLOCK_SAMPLES}",
                model.sr, model.hop_size
            )));
        }
        Ok(Self {
            model,
            noisy: Array2::zeros((1, BLOCK_SAMPLES)),
            enhanced: Array2::zeros((1, BLOCK_SAMPLES)),
            failed: false,
        })
    }

    /// Retard ajouté au signal, en échantillons à 48 kHz : fenêtre de la
    /// transformée moins le pas, plus l'anticipation du modèle (même formule
    /// que le binaire `deep-filter` de libDF).
    pub fn latency_samples(&self) -> usize {
        self.model.fft_size - self.model.hop_size + self.model.lookahead * self.model.hop_size
    }

    /// Débruite un bloc de 10 ms en place. Si libDF échoue, le bloc passe
    /// tel quel ; la sortie est toujours finie et bornée à [-1, 1].
    pub fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for (noisy, sample) in self.noisy.iter_mut().zip(block.iter()) {
            *noisy = model_input(*sample);
        }
        if let Err(error) = self
            .model
            .process(self.noisy.view(), self.enhanced.view_mut())
        {
            if !std::mem::replace(&mut self.failed, true) {
                tracing::warn!("réduction de bruit « Avancée » : {error}");
            }
            return;
        }
        for (sample, enhanced) in block.iter_mut().zip(self.enhanced.iter()) {
            *sample = if enhanced.is_finite() {
                enhanced.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
    }
}

/// Plus grande amplitude donnée à libDF. Il écrit un avertissement
/// (« Possible clipping detected ») dans le journal pour chaque bloc dont
/// un échantillon dépasse 0,9999, et le gain du micro écrête à 1,0 : un
/// micro saturé en écrirait 100 par seconde. Borner à 0,9999, c'est
/// −0,0009 dB sur les seuls échantillons déjà écrêtés : inaudible.
const MODEL_INPUT_LIMIT: f32 = 0.9999;

/// Échantillon donné à libDF : fini (un NaN ou un infini contaminerait
/// ses états pour de bon : micro muet jusqu'au changement de niveau) et
/// borné sous son seuil d'écrêtage.
fn model_input(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-MODEL_INPUT_LIMIT, MODEL_INPUT_LIMIT)
    } else {
        0.0
    }
}

/// Construction du réducteur pour l'étage, appelée sur son thread.
pub(super) fn build() -> Result<Box<dyn Denoiser>, AudioError> {
    Ok(Box::new(DeepFilter::new()?))
}

/// DeepFilterNet sur son thread, exactement comme le client s'en sert
/// (aller-retour par bloc, délai de réponse borné). Public pour le banc de
/// mesure, qui chiffre ainsi le chemin du produit.
pub struct HostedDeepFilter {
    remote: super::hosted::Remote,
}

impl HostedDeepFilter {
    /// Lance le thread et attend la construction du modèle (lente : pas sur
    /// un chemin audio).
    pub fn start() -> Result<Self, AudioError> {
        let (remote, built) =
            super::hosted::spawn(std::sync::Arc::new(build), super::hosted::REPLY_TIMEOUT)
                .map_err(AudioError::denoise)?;
        built
            .recv()
            .map_err(|_| AudioError::denoise("construction interrompue"))??;
        Ok(Self { remote })
    }

    /// Débruite un bloc de 10 ms par le thread du réducteur ; erreur si la
    /// réponse tarde plus que le client ne l'attend, ou si le thread s'est
    /// arrêté (ce côté ne sert alors plus).
    pub fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) -> Result<(), AudioError> {
        self.remote.denoise(block).map_err(AudioError::denoise)
    }
}

impl Denoiser for DeepFilter {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        self.process(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    fn run(filter: &mut DeepFilter, input: &[f32]) -> Vec<f32> {
        let mut output = Vec::with_capacity(input.len());
        for chunk in input.as_chunks::<BLOCK_SAMPLES>().0 {
            let mut block = *chunk;
            filter.process(&mut block);
            output.extend_from_slice(&block);
        }
        output
    }

    /// F126 : « Avancée » baisse un bruit généré de plus de 10 dB (mesuré
    /// après une seconde de mise en route), et retarde de 40 ms au plus.
    #[test]
    fn advanced_reduces_generated_noise_by_more_than_10_db() {
        let mut filter = DeepFilter::new().expect("modèle embarqué");
        assert!(filter.latency_samples() <= 40 * 48, "latence ≤ 40 ms");
        let noise = white_noise(0.05, 3 * 48_000, 3);
        let output = run(&mut filter, &noise);
        let reduction_db = 20.0 * (rms(&noise[48_000..]) / rms(&output[48_000..])).log10();
        assert!(reduction_db > 10.0, "réduction de {reduction_db} dB");
    }

    /// Aucun échantillon invalide sur du silence numérique (30 s), ni sur la
    /// voix qui suit, ni sur un signal saturé.
    #[test]
    fn silence_and_overload_give_no_invalid_sample() {
        let mut filter = DeepFilter::new().expect("modèle embarqué");
        let silence = run(&mut filter, &vec![0.0; 30 * 48_000]);
        assert!(silence.iter().all(|sample| sample.is_finite()));
        let loud: Vec<f32> = white_noise(1.0, 48_000, 4)
            .into_iter()
            .map(|sample| sample * 4.0)
            .collect();
        let after = run(&mut filter, &loud);
        assert!(
            after
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
        );
    }

    /// Un bruit très faible mais non nul ne donne aucun échantillon
    /// invalide. libDF rend des zéros sans appeler le modèle quand le carré
    /// moyen d'un bloc reste sous 1e-7 (efficace 3,2e-4) : un bruit à 1e-5
    /// n'atteindrait jamais le modèle. Bruit uniforme à 1e-3 (efficace
    /// 5,8e-4), le plus faible qui passe par le modèle à coup sûr.
    #[test]
    fn faint_noise_gives_no_invalid_sample() {
        let mut filter = DeepFilter::new().expect("modèle embarqué");
        let faint = white_noise(1e-3, 2 * 48_000, 5);
        assert!(rms(&faint).powi(2) > 1e-7, "doit atteindre le modèle");
        let output = run(&mut filter, &faint);
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    /// Signal proche d'une voix, que le modèle laisse passer (un sinus
    /// stable ou un bruit blanc sont effacés) : dents de scie dont la
    /// hauteur glisse entre 120 et 180 Hz, en syllabes de 250 ms.
    fn voice_like(len: usize) -> Vec<f32> {
        use std::f32::consts::TAU;
        let mut phase = 0.0_f32;
        (0..len)
            .map(|index| {
                let time = index as f32 / SAMPLE_RATE as f32;
                let pitch = 150.0 + 30.0 * (TAU * 1.5 * time).sin();
                phase = (phase + pitch / SAMPLE_RATE as f32).fract();
                let syllable = (TAU * 2.0 * time).sin().abs();
                0.3 * syllable * (2.0 * phase - 1.0)
            })
            .collect()
    }

    /// Un bloc avec NaN et infinis ne contamine pas libDF : le signal
    /// normal qui suit ressort, fini et non nul, comme d'un réducteur neuf.
    #[test]
    fn an_invalid_block_does_not_mute_the_microphone() {
        let mut filter = DeepFilter::new().expect("modèle embarqué");
        let mut invalid = [0.1; BLOCK_SAMPLES];
        invalid[0] = f32::NAN;
        invalid[1] = f32::INFINITY;
        invalid[2] = f32::NEG_INFINITY;
        filter.process(&mut invalid);
        assert!(invalid.iter().all(|sample| sample.is_finite()));
        let voice = voice_like(48_000);
        let output = run(&mut filter, &voice);
        let clean = run(&mut DeepFilter::new().expect("modèle embarqué"), &voice);
        assert!(output.iter().all(|sample| sample.is_finite()));
        let (after, fresh) = (rms(&output[24_000..]), rms(&clean[24_000..]));
        assert!(
            fresh > 0.0 && after > 0.5 * fresh,
            "sortie {after}, neuf {fresh}"
        );
    }

    /// Avertissements « clipping » de libDF écrits par ce thread (les tests
    /// tournent en parallèle, chacun sur son thread).
    mod clipping_log {
        use std::cell::Cell;

        thread_local! {
            static WARNINGS: Cell<usize> = const { Cell::new(0) };
        }

        struct Capture;

        impl log::Log for Capture {
            fn enabled(&self, _: &log::Metadata<'_>) -> bool {
                true
            }

            fn log(&self, record: &log::Record<'_>) {
                if record.level() == log::Level::Warn
                    && record.args().to_string().contains("clipping")
                {
                    WARNINGS.with(|count| count.set(count.get() + 1));
                }
            }

            fn flush(&self) {}
        }

        static CAPTURE: Capture = Capture;

        /// Installe le journal de test (une fois par processus) et rend le
        /// compte de ce thread.
        pub(super) fn count() -> usize {
            let _ = log::set_logger(&CAPTURE);
            log::set_max_level(log::LevelFilter::Warn);
            WARNINGS.with(Cell::get)
        }
    }

    /// Un micro saturé n'écrit rien dans le journal : libDF avertit bien
    /// pour un bloc qui touche 1,0 (vérifié sur le modèle brut), mais
    /// l'entrée que lui donne `process` reste sous son seuil.
    #[test]
    fn a_saturated_microphone_does_not_flood_the_log() {
        let mut filter = DeepFilter::new().expect("modèle embarqué");
        let before = clipping_log::count();
        filter.noisy.fill(1.0);
        filter
            .model
            .process(filter.noisy.view(), filter.enhanced.view_mut())
            .expect("bloc brut");
        let raw = clipping_log::count() - before;
        assert!(raw >= 1, "libDF n'a pas averti sur un bloc saturé");
        for _ in 0..100 {
            let mut saturated = [1.0; BLOCK_SAMPLES];
            filter.process(&mut saturated);
            let mut negative = [-1.0; BLOCK_SAMPLES];
            filter.process(&mut negative);
        }
        assert_eq!(
            clipping_log::count() - before,
            raw,
            "avertissements par bloc"
        );
    }
}
