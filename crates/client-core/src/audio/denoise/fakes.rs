//! Réducteurs de test, commandés par le test : aucun ne dépend de la
//! vitesse de la machine (construction retenue jusqu'au feu vert, réducteur
//! figé jusqu'à ce que le test le libère).

use super::Denoiser;
use crate::audio::BLOCK_SAMPLES;

/// Multiplie le signal par un facteur, sans état.
pub(crate) struct Scale(pub(crate) f32);

impl Denoiser for Scale {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for sample in block.iter_mut() {
            *sample *= self.0;
        }
    }
}

#[cfg(feature = "deepfilter")]
pub(crate) use advanced::*;

#[cfg(feature = "deepfilter")]
mod advanced {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};

    use super::{Denoiser, Scale};
    use crate::audio::denoise::Build;
    use crate::audio::{AudioError, BLOCK_SAMPLES};

    /// Construction d'un réducteur « Avancée » de test.
    pub(crate) struct FakeBuild {
        pub(crate) build: Build,
        /// Nombre de constructions lancées.
        pub(crate) builds: Arc<AtomicUsize>,
    }

    impl FakeBuild {
        /// Construction immédiate par `make`, comptée.
        pub(crate) fn new(
            make: impl Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync + 'static,
        ) -> Self {
            let builds = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&builds);
            let build: Build = Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                make()
            });
            Self { build, builds }
        }

        /// Construction par `make` retenue jusqu'au feu vert du test (un
        /// envoi sur la file rendue ; la fermer fait échouer la
        /// construction).
        pub(crate) fn gated(
            make: impl Fn() -> Box<dyn Denoiser> + Send + Sync + 'static,
        ) -> (Self, mpsc::Sender<()>) {
            let (go, gate) = mpsc::channel::<()>();
            let gate = Mutex::new(gate);
            let fake = Self::new(move || {
                let gate = gate.lock().expect("feu vert");
                gate.recv()
                    .map_err(|_| AudioError::Denoise("construction annulée".into()))?;
                Ok(make())
            });
            (fake, go)
        }

        /// Constructions lancées jusqu'ici.
        pub(crate) fn count(&self) -> usize {
            self.builds.load(Ordering::SeqCst)
        }
    }

    /// Construction en échec (modèle illisible).
    pub(crate) fn failing() -> FakeBuild {
        FakeBuild::new(|| Err(AudioError::Denoise("modèle illisible".into())))
    }

    /// Réducteur à état : note le premier échantillon de chaque bloc reçu,
    /// puis le multiplie par 0,25.
    pub(crate) struct Recorder(pub(crate) Arc<Mutex<Vec<f32>>>);

    impl Denoiser for Recorder {
        fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
            self.0.lock().expect("journal du faux").push(block[0]);
            Scale(0.25).denoise(block);
        }
    }

    /// Réducteur qui répond (×0,25) aux `after` premiers blocs, puis se fige
    /// sur chaque bloc jusqu'à un envoi du test (réponse en retard) ou la
    /// fermeture de sa file.
    pub(crate) struct Stalling {
        answered: usize,
        after: usize,
        release: mpsc::Receiver<()>,
    }

    impl Denoiser for Stalling {
        fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
            if self.answered >= self.after {
                let _ = self.release.recv();
            }
            self.answered += 1;
            Scale(0.25).denoise(block);
        }
    }

    /// Construction immédiate d'un [`Stalling`] ; la file rendue le libère.
    /// Une construction suivante (nouvel essai) donne un réducteur qui ne se
    /// fige pas.
    pub(crate) fn stalling(after: usize) -> (FakeBuild, mpsc::Sender<()>) {
        let (release_tx, release) = mpsc::channel();
        let release = Mutex::new(Some(release));
        let fake = FakeBuild::new(move || {
            let taken = release.lock().expect("file du faux").take();
            let release = taken.unwrap_or_else(|| mpsc::channel().1);
            Ok(Box::new(Stalling {
                answered: 0,
                after,
                release,
            }))
        });
        (fake, release_tx)
    }
}
