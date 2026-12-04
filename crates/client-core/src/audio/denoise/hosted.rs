//! Réducteur hébergé sur son propre thread. DeepFilterNet est long à
//! construire (environ 200 ms) et son état n'est pas `Send` (libDF garde
//! des `Rc`) : il est donc construit, utilisé et libéré sur un thread à lui,
//! jamais sur le thread de traitement.
//!
//! Le thread de traitement demande le réducteur, regarde à chaque bloc s'il
//! est prêt (sans attendre), puis lui passe chaque bloc et attend sa
//! réponse, au plus [`REPLY_TIMEOUT`] : un aller-retour par bloc de 10 ms,
//! par deux files d'une place (aucune allocation par bloc). Rendre le
//! réducteur ferme sa file : son thread s'arrête et libère le modèle de son
//! côté.
//!
//! Construction en échec, thread arrêté ou réponse trop lente : le
//! réducteur est abandonné et l'emplacement passe à « indisponible », sans
//! nouvel essai tant que le niveau n'est pas choisi de nouveau.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::Denoiser;
use crate::audio::{AudioError, BLOCK_SAMPLES};

/// Construction d'un réducteur, appelée sur son thread.
pub(crate) type Build = Arc<dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync>;

/// Attente maximale de la réponse du réducteur pour un bloc : trois blocs
/// (30 ms). DeepFilterNet rend un bloc en 0,2 ms (p99 sous 1 ms sur un M3) ;
/// un réducteur qui dépasse trois blocs ne tient de toute façon plus le
/// temps réel, et le thread de traitement, qui alimente aussi le
/// haut-parleur et lit les commandes, ne doit pas l'attendre davantage.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_millis(30);

type Block = [f32; BLOCK_SAMPLES];

/// Réducteur absent, en construction, prêt ou abandonné.
pub(super) enum Slot {
    Empty,
    Loading {
        remote: Remote,
        built: mpsc::Receiver<Result<(), AudioError>>,
    },
    Ready(Remote),
    /// Construction en échec ou réducteur abandonné : pas de nouvel essai
    /// avant le prochain [`Slot::request`].
    Unavailable,
}

/// Côté thread de traitement d'un réducteur hébergé.
pub(crate) struct Remote {
    blocks: mpsc::SyncSender<Block>,
    results: mpsc::Receiver<Block>,
    /// Attente maximale d'une réponse : [`REPLY_TIMEOUT`] (plus long dans
    /// les tests où le réducteur doit toujours répondre, pour qu'une
    /// machine de CI chargée ne le fasse pas abandonner).
    timeout: Duration,
}

/// Le réducteur hébergé ne répond plus.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Lost {
    /// Pas de réponse dans le délai : réducteur trop lent ou figé.
    #[error("pas de réponse dans le délai (machine trop lente ?)")]
    TooSlow,
    /// Le thread du réducteur s'est arrêté (panique de libDF).
    #[error("thread du réducteur arrêté")]
    Stopped,
}

/// Lance le thread d'un réducteur ; rend son côté (réponses attendues au
/// plus `timeout`) et la file qui dira si la construction a réussi.
pub(crate) fn spawn(
    build: Build,
    timeout: Duration,
) -> std::io::Result<(Remote, mpsc::Receiver<Result<(), AudioError>>)> {
    let (blocks, incoming) = mpsc::sync_channel::<Block>(1);
    let (outgoing, results) = mpsc::sync_channel::<Block>(1);
    let (done, built) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("disvoice-denoise".into())
        .spawn(move || host(build.as_ref(), &done, &incoming, &outgoing))?;
    let remote = Remote {
        blocks,
        results,
        timeout,
    };
    Ok((remote, built))
}

impl Slot {
    /// Lance la construction si le réducteur n'est ni prêt ni en cours.
    pub(super) fn request(&mut self, build: &Build, timeout: Duration) {
        if matches!(self, Self::Loading { .. } | Self::Ready(_)) {
            return;
        }
        match spawn(Arc::clone(build), timeout) {
            Ok((remote, built)) => *self = Self::Loading { remote, built },
            Err(error) => {
                tracing::warn!("réduction de bruit « Avancée » : thread non créé : {error}");
                *self = Self::Unavailable;
            }
        }
    }

    /// Suit la construction, sans jamais bloquer ; un échec est journalisé
    /// et rend l'emplacement indisponible.
    pub(super) fn poll(&mut self) {
        let Self::Loading { built, .. } = self else {
            return;
        };
        match built.try_recv() {
            Ok(Ok(())) => {
                if let Self::Loading { remote, .. } = std::mem::replace(self, Self::Empty) {
                    *self = Self::Ready(remote);
                }
            }
            Ok(Err(error)) => {
                tracing::warn!("réduction de bruit « Avancée » indisponible : {error}");
                *self = Self::Unavailable;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                tracing::warn!("réduction de bruit « Avancée » : construction interrompue");
                *self = Self::Unavailable;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    pub(super) fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }

    pub(super) fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }

    /// Débruite un bloc par le réducteur prêt. Rend `false` si le bloc n'a
    /// pas été traité (il est alors laissé tel quel) : réducteur pas prêt,
    /// ou perdu à l'instant, auquel cas il est abandonné, sans attendre une
    /// réponse en retard qui serait prise pour celle du bloc suivant.
    pub(super) fn denoise(&mut self, block: &mut Block) -> bool {
        let Self::Ready(remote) = self else {
            return false;
        };
        match remote.denoise(block) {
            Ok(()) => true,
            Err(lost) => {
                tracing::warn!("réduction de bruit « Avancée » abandonnée : {lost}");
                *self = Self::Unavailable;
                false
            }
        }
    }

    /// Rend le réducteur (ou abandonne sa construction) : le prochain
    /// [`Self::request`] en construira un neuf, à l'état remis à zéro.
    pub(super) fn release(&mut self) {
        *self = Self::Empty;
    }
}

impl Remote {
    /// Aller-retour avec le thread du réducteur, borné par son délai. En
    /// cas d'erreur, le bloc n'est pas modifié et ce côté ne doit plus
    /// servir.
    pub(crate) fn denoise(&mut self, block: &mut Block) -> Result<(), Lost> {
        if let Err(error) = self.blocks.try_send(*block) {
            return Err(match error {
                // La file n'est pleine que si une réponse a été abandonnée :
                // ce côté n'aurait pas dû resservir.
                mpsc::TrySendError::Full(_) => Lost::TooSlow,
                mpsc::TrySendError::Disconnected(_) => Lost::Stopped,
            });
        }
        match self.results.recv_timeout(self.timeout) {
            Ok(denoised) => {
                *block = denoised;
                Ok(())
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Lost::TooSlow),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Lost::Stopped),
        }
    }
}

/// Thread du réducteur : construction, puis un bloc rendu pour chaque bloc
/// reçu, jusqu'à la fermeture de la file.
fn host(
    build: &(dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync),
    done: &mpsc::SyncSender<Result<(), AudioError>>,
    incoming: &mpsc::Receiver<Block>,
    outgoing: &mpsc::SyncSender<Block>,
) {
    let mut denoiser = match build() {
        Ok(denoiser) => denoiser,
        Err(error) => {
            let _ = done.send(Err(error));
            return;
        }
    };
    if done.send(Ok(())).is_err() {
        return;
    }
    while let Ok(mut block) = incoming.recv() {
        denoiser.denoise(&mut block);
        if outgoing.send(block).is_err() {
            return;
        }
    }
}
