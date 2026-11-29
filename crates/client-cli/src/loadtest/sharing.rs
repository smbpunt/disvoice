//! Partage d'écran d'un client simulé (`loadtest --screen`) : le partageur
//! annonce son partage et ouvre sa session `screen` dès son entrée dans le
//! canal ; le spectateur regarde le partage de son canal quelques secondes
//! après le début de la mesure (`watch_share`, puis son offre).

use std::time::{Duration, Instant};

use anyhow::bail;
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ClientMessage, MediaSession, RequestId, ServerMessage, ShareAudio, ShareSource, UserId,
};
use tokio::sync::watch;

use crate::screen::{ScreenLink, ScreenReport, ScreenRole};

/// Rôle d'un client dans les partages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScreenPart {
    /// Ni partage ni spectateur.
    None,
    /// Partage son écran.
    Sharer,
    /// Regarde le partage de son canal.
    Viewer,
}

impl ScreenPart {
    /// Nom affiché dans le rapport.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Sharer => "partageur",
            Self::Viewer => "spectateur",
        }
    }
}

/// Réglages des partages synthétiques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScreenSettings {
    /// Débit d'un partage, en kbit/s.
    pub(super) kbps: u32,
    /// Images par seconde.
    pub(super) fps: u32,
    /// Délai entre le début de la mesure et `watch_share`.
    pub(super) watch_after: Duration,
}

/// Partage d'écran d'un client.
pub(super) struct ClientScreen {
    part: ScreenPart,
    settings: ScreenSettings,
    link: Option<ScreenLink>,
    connected: Option<watch::Receiver<bool>>,
    /// Requêtes du partage, dont un refus arrête le client.
    requests: Vec<RequestId>,
    watch_at: Option<Instant>,
}

impl ClientScreen {
    /// Partage d'un client de ce rôle.
    pub(super) fn new(part: ScreenPart, settings: ScreenSettings) -> Self {
        Self {
            part,
            settings,
            link: None,
            connected: None,
            requests: Vec::new(),
            watch_at: None,
        }
    }

    /// Juste après l'entrée dans le canal : un partageur annonce son
    /// partage et ouvre sa session `screen`.
    pub(super) async fn after_join(
        &mut self,
        connection: &mut Connection,
        me: UserId,
    ) -> anyhow::Result<()> {
        if self.part != ScreenPart::Sharer {
            return Ok(());
        }
        let start = ClientMessage::StartShare {
            source: ShareSource::Screen,
            audio: ShareAudio::WithAudio,
        };
        self.requests.push(connection.send(start).await?);
        let role = ScreenRole::Sharer {
            user: me,
            kbps: self.settings.kbps,
            fps: self.settings.fps,
        };
        self.open(connection, role).await
    }

    /// Prêt pour la mesure : un partageur attend que sa session soit établie.
    pub(super) fn is_ready(&self) -> bool {
        match self.part {
            ScreenPart::Sharer => self
                .connected
                .as_ref()
                .is_some_and(|connected| *connected.borrow()),
            ScreenPart::None | ScreenPart::Viewer => true,
        }
    }

    /// La mesure commence à `now` : le spectateur regardera bientôt.
    pub(super) fn measure_started(&mut self, now: Instant) {
        if self.part == ScreenPart::Viewer {
            self.watch_at = Some(now + self.settings.watch_after);
        }
    }

    /// Fait ce qui est dû à `now` : le spectateur regarde `sharer`.
    pub(super) async fn tick(
        &mut self,
        connection: &mut Connection,
        sharer: Option<UserId>,
        now: Instant,
    ) -> anyhow::Result<()> {
        let (Some(at), Some(sharer)) = (self.watch_at, sharer) else {
            return Ok(());
        };
        if at > now {
            return Ok(());
        }
        self.watch_at = None;
        let watch = ClientMessage::WatchShare { user_id: sharer };
        self.requests.push(connection.send(watch).await?);
        self.open(connection, ScreenRole::Viewer).await
    }

    /// Message du serveur : réponse SDP de la session `screen`, ou refus
    /// d'une requête du partage.
    pub(super) async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        if let ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp,
        } = message
        {
            let Some(link) = &self.link else {
                bail!("réponse « écran » sans session");
            };
            link.answer(sdp).await?;
        }
        if let ServerMessage::Error {
            request_id: Some(id),
            error,
        } = message
            && self.requests.contains(id)
        {
            bail!("partage d'écran refusé par le serveur : {error:?}");
        }
        Ok(())
    }

    /// Ferme la session `screen` ; rend son bilan.
    pub(super) async fn finish(self) -> anyhow::Result<Option<ScreenReport>> {
        match self.link {
            Some(link) => Ok(Some(link.finish().await?)),
            None => Ok(None),
        }
    }

    async fn open(&mut self, connection: &mut Connection, role: ScreenRole) -> anyhow::Result<()> {
        let local_ip = connection.local_addr()?.ip();
        let (link, offer) = ScreenLink::start(local_ip, role).await?;
        self.connected = Some(link.connected());
        self.link = Some(link);
        self.requests.push(connection.send(offer).await?);
        Ok(())
    }
}
