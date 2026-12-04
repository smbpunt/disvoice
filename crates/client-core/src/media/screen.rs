//! Chaîne de partage d'un participant du vocal : sa session `screen`, le
//! partage qu'il émet et celui qu'il regarde (F117, F120–F123). Comme
//! [`crate::VoiceSession`], elle ne lit pas le WebSocket : l'appelant lui
//! donne chaque message du serveur ([`ScreenShare::handle_server_message`])
//! et envoie les offres qu'elle rend.
//!
//! Séquences (`docs/PROTOCOL.md`, « Session `screen` ») :
//!
//! - partager : [`PreparedShare::start`], `start_share` avec
//!   [`PreparedShare::source`] et [`PreparedShare::audio`], puis, après
//!   l'`ack`, [`ScreenShare::start_sharing`] et l'offre rendue ;
//! - regarder : `watch_share`, puis, après l'`ack`, [`ScreenShare::watch`]
//!   et l'offre rendue s'il y en a une (pas d'offre pour basculer d'un
//!   partage à l'autre : le serveur change la source des pistes).

use std::net::IpAddr;

use disvoice_protocol::{
    ClientMessage, MediaSession, ServerMessage, SessionDescription, UserId, VideoBitrate,
};
use tokio::sync::{mpsc, watch};

use super::MediaError;
use super::sender::{PreparedShare, ShareSender};
use super::share::ScreenSignal;
use super::traits::VideoDecoder;
use super::viewer::{LatestFrame, ShareViewer};
use crate::voice::screen_transport::{ScreenSession, ScreenTracks, SenderSignals, ViewerRoutes};
use crate::voice::{IncomingFrame, VoiceError};

/// Session `screen` d'un participant du vocal, et ses partages.
pub struct ScreenShare {
    me: UserId,
    session: ScreenSession,
    sender: Option<ShareSender>,
    viewer: Option<(UserId, ShareViewer)>,
}

impl ScreenShare {
    /// Prépare la session sur `local_ip` (adresse locale vers le serveur,
    /// [`crate::Connection::local_addr`]) pour l'utilisateur `me`. Rien ne
    /// part avant le premier partage émis ou regardé.
    pub async fn open(local_ip: IpAddr, me: UserId) -> Result<Self, MediaError> {
        let session = ScreenSession::start(local_ip).await?;
        Ok(Self {
            me,
            session,
            sender: None,
            viewer: None,
        })
    }

    /// Relie la capture démarrée à la session, sous le plafond `cap` du
    /// serveur (`share_max_bitrate`). À appeler après l'`ack` de
    /// `start_share` ; rend l'offre à envoyer, s'il y en a une.
    pub async fn start_sharing(
        &mut self,
        prepared: PreparedShare,
        cap: VideoBitrate,
    ) -> Result<Option<ClientMessage>, MediaError> {
        if self.sender.is_some() {
            return Err(MediaError::AlreadySharing);
        }
        let tracks = ScreenTracks::sharing(prepared.audio());
        let signals = std::sync::Arc::new(SenderSignals::default());
        let sender = ShareSender::start(
            prepared,
            &self.session.outlet(),
            std::sync::Arc::clone(&signals),
            cap,
        )?;
        self.session.set_sender(Some(signals)).await?;
        self.sender = Some(sender);
        self.offer(tracks).await
    }

    /// Arrête le partage émis (capture et encodage). Le `stop_share` reste
    /// à envoyer par l'appelant s'il en est à l'origine.
    pub async fn stop_sharing(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = self.session.set_sender(None).await;
            sender.stop().await;
        }
    }

    /// Regarde le partage de `sharer`, décodé par `decoder`, son joué par le
    /// moteur audio (`audio` : [`crate::VoiceLink::share`]). À appeler après
    /// l'`ack` de `watch_share` ; remplace le partage regardé. Rend l'offre à
    /// envoyer si les pistes de réception manquent encore.
    pub async fn watch(
        &mut self,
        sharer: UserId,
        decoder: Box<dyn VideoDecoder>,
        audio: mpsc::Sender<IncomingFrame>,
    ) -> Result<Option<ClientMessage>, MediaError> {
        self.unwatch().await;
        let (viewer, video) = ShareViewer::start(decoder, self.session.outlet())?;
        self.session
            .set_viewer(Some(ViewerRoutes { video, audio }))
            .await?;
        self.session.watch(Some(sharer)).await?;
        self.viewer = Some((sharer, viewer));
        self.offer(ScreenTracks::watching()).await
    }

    /// Ne regarde plus rien. Le `unwatch_share` reste à envoyer par
    /// l'appelant s'il en est à l'origine.
    pub async fn unwatch(&mut self) {
        if let Some((_, viewer)) = self.viewer.take() {
            let _ = self.session.watch(None).await;
            // La session lâche la file du décodeur : son fil s'arrête.
            let _ = self.session.set_viewer(None).await;
            viewer.join().await;
        }
    }

    /// Partage regardé.
    pub fn watched(&self) -> Option<UserId> {
        self.viewer.as_ref().map(|(sharer, _)| *sharer)
    }

    /// Partage-t-on ?
    pub fn is_sharing(&self) -> bool {
        self.sender.is_some()
    }

    /// Dernière image décodée du partage regardé.
    pub fn frames(&self) -> Option<LatestFrame> {
        self.viewer.as_ref().map(|(_, viewer)| viewer.frames())
    }

    /// Suivi de l'état de la session : `true` une fois établie.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.session.connection_state()
    }

    /// Traite un message du serveur s'il concerne la chaîne de partage :
    /// réponse SDP de la session `screen`, nouveau plafond, fin du partage
    /// émis ou regardé. Rend l'offre suivante à envoyer, le cas échéant.
    pub async fn handle_server_message(
        &mut self,
        message: &ServerMessage,
    ) -> Result<Option<ClientMessage>, MediaError> {
        match ScreenSignal::from_message(message, self.me, self.watched()) {
            Some(ScreenSignal::Answer(sdp)) => {
                let next = self.session.accept_answer(sdp.into_inner()).await?;
                return offer_message(next);
            }
            Some(ScreenSignal::Cap(cap)) => {
                if let Some(sender) = &self.sender {
                    sender.set_cap(cap);
                }
            }
            Some(ScreenSignal::OwnShareEnded(reason)) => {
                tracing::info!("partage arrêté : {reason:?}");
                self.stop_sharing().await;
            }
            Some(ScreenSignal::WatchedShareEnded) => self.unwatch().await,
            None => {}
        }
        Ok(None)
    }

    /// Ferme la session et arrête les partages (le serveur ferme aussi la
    /// session quand on quitte le vocal).
    pub async fn close(mut self) {
        self.stop_sharing().await;
        self.unwatch().await;
        self.session.close().await;
    }

    async fn offer(&self, tracks: ScreenTracks) -> Result<Option<ClientMessage>, MediaError> {
        let offer = self.session.want(tracks).await?;
        offer_message(offer)
    }
}

impl std::fmt::Debug for ScreenShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ScreenShare")
            .field("me", &self.me)
            .field("sharing", &self.is_sharing())
            .field("watched", &self.watched())
            .finish_non_exhaustive()
    }
}

/// Offre SDP de la session `screen`, en message.
fn offer_message(sdp: Option<String>) -> Result<Option<ClientMessage>, MediaError> {
    sdp.map(|sdp| {
        let sdp = SessionDescription::new(sdp).map_err(VoiceError::sdp)?;
        Ok(ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp,
        })
    })
    .transpose()
}
