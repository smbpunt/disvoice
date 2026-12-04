//! Chaîne de partage d'écran du moteur (F117–F125) : la session `screen`
//! ([`ScreenShare`]) du vocal actif, la source ouverte avant l'annonce et
//! l'image du partage regardé, publiée pour l'interface. Couche fine : le
//! modèle décide ([`crate::app::command::ShareCommand`]), ce module
//! exécute et rend ce qui arrive ([`ShareEvent`]).
//!
//! Le choix de la source et l'ouverture de la capture peuvent prendre des
//! secondes (sélecteur du système) : ils tournent hors du moteur, et leur
//! résultat revient par une boîte aux lettres, marqué d'un numéro de
//! génération pour écarter celui d'un choix abandonné entre-temps.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Interval, MissedTickBehavior};

use crate::app::model::ShareEvent;
use crate::media::{
    LatestFrame, PickError, PreparedShare, ScreenShare, SendState, SourceOption, SourcePicker,
    VideoCodecs, VideoFrame,
};
use crate::servers::ServerId;

/// Relève de l'état d'envoi du partage émis (F125).
const SEND_STATE_POLL: Duration = Duration::from_millis(500);

/// Ce que le système fournit au partage d'écran (F117, F129) :
/// implémenté par `disvoice-platform`, ou par des faux en test.
#[derive(Clone)]
pub struct ShareBackend {
    /// Disponibilité et choix de la source.
    pub picker: Arc<dyn SourcePicker>,
    /// Encodeur et décodeur H.264.
    pub codecs: Arc<dyn VideoCodecs>,
}

/// Image du partage regardé, la dernière seulement ; `None` quand rien
/// n'est regardé.
pub type VideoFeed = watch::Receiver<Option<Arc<VideoFrame>>>;

/// Ce qui réveille la chaîne.
pub(super) enum Wake {
    /// Sources listées pour le choix de cette génération.
    Listed(u64, Option<Vec<SourceOption>>),
    /// Source ouverte (ou échec) pour le choix de cette génération.
    Opened(u64, Result<PreparedShare, PickError>),
    /// Nouvel état de la session `screen`.
    Connection(Link),
    /// La source partagée s'est arrêtée d'elle-même.
    SourceEnded,
    /// Relève de l'état d'envoi.
    Tick,
    /// Un décodeur peut-il être créé (vérifié au lancement) ?
    Decoder(bool),
    /// Coupe la session `screen` sous la chaîne, comme une perte ICE
    /// (tests).
    #[cfg(test)]
    LoseSession,
}

/// État de la session `screen` vu par la chaîne.
pub(super) enum Link {
    /// Établie.
    Up,
    /// Pas (ou plus) établie, la boucle de la session tourne encore.
    Down,
    /// Boucle de la session terminée (échec ICE, fermeture).
    Ended,
}

/// Session `screen` ouverte et ce qu'on en suit.
pub(super) struct Screen {
    pub(super) server: ServerId,
    pub(super) share: ScreenShare,
    connected: watch::Receiver<bool>,
    up: bool,
    /// Fin de la source du partage émis, suivie tant qu'il part.
    pub(super) ended: Option<watch::Receiver<bool>>,
    /// Dernier état d'envoi rendu au modèle.
    sent: Option<SendState>,
}

impl Screen {
    pub(super) fn new(server: ServerId, share: ScreenShare) -> Self {
        Self {
            server,
            connected: share.connection_state(),
            share,
            up: false,
            ended: None,
            sent: None,
        }
    }
}

/// Chaîne de partage tenue par le moteur.
pub(super) struct ShareDriver {
    pub(super) backend: Option<ShareBackend>,
    pub(super) screen: Option<Screen>,
    /// Source ouverte, pas encore reliée à la session.
    pub(super) prepared: Option<PreparedShare>,
    /// Numéro du choix de source en cours.
    pub(super) generation: u64,
    pub(super) inbox: mpsc::UnboundedSender<Wake>,
    wakes: mpsc::UnboundedReceiver<Wake>,
    video: watch::Sender<Option<Arc<VideoFrame>>>,
    forward: Option<JoinHandle<()>>,
    tick: Interval,
}

impl ShareDriver {
    /// Chaîne au repos ; la vérification du décodeur part en tâche de fond.
    pub(super) fn new(backend: Option<ShareBackend>) -> (Self, VideoFeed) {
        let (inbox, wakes) = mpsc::unbounded_channel();
        let (video, feed) = watch::channel(None);
        let mut tick = tokio::time::interval(SEND_STATE_POLL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let driver = Self {
            backend,
            screen: None,
            prepared: None,
            generation: 0,
            inbox,
            wakes,
            video,
            forward: None,
            tick,
        };
        driver.check_decoder();
        (driver, feed)
    }

    /// Vérifie hors du moteur qu'un décodeur se crée (F129) ; la réponse
    /// arrive comme un réveil.
    fn check_decoder(&self) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            let available = tokio::task::spawn_blocking(move || backend.codecs.decoder().is_ok())
                .await
                .unwrap_or(false);
            let _ = inbox.send(Wake::Decoder(available));
        });
    }

    /// Prochain réveil ; n'aboutit jamais sans cause.
    pub(super) async fn next_wake(&mut self) -> Wake {
        let sharing = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.share.is_sharing());
        let screen = self.screen.as_mut();
        let (connected, ended) = match screen {
            Some(screen) => (Some(&mut screen.connected), screen.ended.as_mut()),
            None => (None, None),
        };
        tokio::select! {
            Some(wake) = self.wakes.recv() => wake,
            state = changed(connected) => Wake::Connection(state),
            () = source_end(ended) => Wake::SourceEnded,
            _ = self.tick.tick(), if sharing => Wake::Tick,
        }
    }

    /// Traite un réveil ; rend ce que le modèle doit savoir.
    pub(super) async fn wake(&mut self, wake: Wake) -> Option<ShareEvent> {
        match wake {
            Wake::Listed(generation, sources) => {
                (generation == self.generation).then_some(ShareEvent::Listed(sources))
            }
            Wake::Opened(generation, result) => self.opened(generation, result),
            Wake::Connection(Link::Up) => {
                let screen = self.screen.as_mut()?;
                screen.up = true;
                Some(ShareEvent::SessionUp)
            }
            // Pas encore établie : rien de perdu ; la fin de la boucle
            // (`Ended`) dira l'échec.
            Wake::Connection(Link::Down) if !self.screen.as_ref()?.up => None,
            Wake::Connection(Link::Down | Link::Ended) => {
                self.close_screen().await;
                Some(ShareEvent::SessionLost)
            }
            Wake::SourceEnded => {
                self.screen.as_mut()?.ended = None;
                Some(ShareEvent::SourceEnded)
            }
            Wake::Decoder(available) => Some(ShareEvent::WatchSupport(available)),
            #[cfg(test)]
            Wake::LoseSession => {
                crate::media::lose(self.screen.as_ref()?.share.session()).await;
                None
            }
            Wake::Tick => {
                let screen = self.screen.as_mut()?;
                let state = screen.share.send_state()?;
                if screen.sent == Some(state) {
                    return None;
                }
                screen.sent = Some(state);
                Some(ShareEvent::SendState(state))
            }
        }
    }

    fn opened(
        &mut self,
        generation: u64,
        result: Result<PreparedShare, PickError>,
    ) -> Option<ShareEvent> {
        if generation != self.generation {
            // Choix abandonné entre-temps.
            if let Ok(prepared) = result {
                release(prepared);
            }
            return None;
        }
        let announced = match result {
            Ok(prepared) => {
                let announced = (prepared.source(), prepared.audio());
                if let Some(previous) = self.prepared.replace(prepared) {
                    release(previous);
                }
                Ok(announced)
            }
            Err(error) => Err(error),
        };
        Some(ShareEvent::Opened(announced))
    }

    /// Lâche la source ouverte et écarte le choix en cours.
    pub(super) fn discard(&mut self) {
        self.generation += 1;
        if let Some(prepared) = self.prepared.take() {
            release(prepared);
        }
    }

    /// Publie l'image du partage regardé, la dernière seulement.
    pub(super) fn show(&mut self, mut frames: LatestFrame) {
        self.hide();
        let video = self.video.clone();
        self.forward = Some(tokio::spawn(async move {
            while frames.changed().await.is_ok() {
                let frame = frames.borrow_and_update().clone();
                video.send_replace(frame);
            }
        }));
    }

    /// Plus aucune image publiée.
    pub(super) fn hide(&mut self) {
        if let Some(forward) = self.forward.take() {
            forward.abort();
        }
        self.video.send_replace(None);
    }

    /// Ferme la session `screen` et tout ce qui en dépend.
    pub(super) async fn close_screen(&mut self) {
        self.hide();
        if let Some(screen) = self.screen.take() {
            screen.share.close().await;
        }
    }
}

impl Drop for ShareDriver {
    fn drop(&mut self) {
        if let Some(forward) = self.forward.take() {
            forward.abort();
        }
        if let Some(prepared) = self.prepared.take() {
            release(prepared);
        }
    }
}

/// Lâche une source hors du moteur : arrêter la capture du système peut
/// prendre du temps.
pub(super) fn release<T: Send + 'static>(source: T) {
    drop(tokio::task::spawn_blocking(move || drop(source)));
}

/// Prochain changement d'état de la session ; attend sans fin sans
/// session.
async fn changed(connected: Option<&mut watch::Receiver<bool>>) -> Link {
    let Some(connected) = connected else {
        return std::future::pending().await;
    };
    match connected.changed().await {
        Ok(()) if *connected.borrow_and_update() => Link::Up,
        Ok(()) => Link::Down,
        Err(_) => Link::Ended,
    }
}

/// Fin de la source du partage émis ; attend sans fin sinon.
async fn source_end(ended: Option<&mut watch::Receiver<bool>>) {
    let Some(ended) = ended else {
        return std::future::pending().await;
    };
    if ended.wait_for(|ended| *ended).await.is_err() {
        // Partage arrêté : plus rien à suivre.
        std::future::pending::<()>().await;
    }
}
