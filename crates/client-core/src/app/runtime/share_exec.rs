//! Effets du partage d'écran exécutés par le moteur : choix de la source,
//! session `screen` du vocal actif, partage émis et regardé, offres SDP et
//! messages du serveur pour la chaîne (F117–F125).

use disvoice_protocol::{ClientMessage, UserId};
use tokio::sync::oneshot;

use super::Engine;
use super::share::{Screen, Wake, release};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::model::ShareEvent;
use crate::i18n::{ErrorText, ShareLabel, Translated};
use crate::media::{
    MediaError, PickError, PreparedShare, ScreenShare, ShareInputs, ShareQuality, SourceKey,
};
use crate::servers::{ServerEvent, ServerEventKind, ServerId};

impl Engine {
    /// Exécute un effet du partage ; rend les effets qui en découlent.
    pub(super) async fn share_command(&mut self, command: ShareCommand) -> Vec<Command> {
        let event = match command {
            ShareCommand::ListSources => {
                self.list_sources();
                None
            }
            ShareCommand::Open { choice, quality } => {
                self.open_source(choice, quality);
                None
            }
            ShareCommand::Discard => {
                self.share.discard();
                None
            }
            ShareCommand::Begin(server) => self.begin_share(server).await,
            ShareCommand::StopSending => {
                if let Some(screen) = self.share.screen.as_mut() {
                    screen.share.stop_sharing().await;
                    screen.ended = None;
                }
                None
            }
            ShareCommand::RequestWatch { server, sharer } => {
                self.request_watch(server, sharer).await
            }
            ShareCommand::View { server, sharer } => self.view_share(server, sharer).await,
            ShareCommand::Unwatch => {
                self.share.hide();
                if let Some(screen) = self.share.screen.as_mut() {
                    screen.share.unwatch().await;
                }
                None
            }
            ShareCommand::Close => {
                self.share.discard();
                self.share.close_screen().await;
                None
            }
        };
        match event {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Réveil de la chaîne de partage.
    pub(super) async fn share_wake(&mut self, wake: Wake) -> Vec<Command> {
        match self.share.wake(wake).await {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Message d'un serveur pour la chaîne : réponse SDP, refus d'une
    /// offre, plafond, fin d'un partage.
    pub(super) async fn share_message(&mut self, event: &ServerEvent) -> Vec<Command> {
        let ServerEventKind::Message(message) = &event.kind else {
            return Vec::new();
        };
        let Some(screen) = self
            .share
            .screen
            .as_mut()
            .filter(|screen| screen.server == event.server)
        else {
            return Vec::new();
        };
        let event = match screen.share.handle_server_message(message).await {
            Ok(offer) => self.send_offer(offer).await,
            Err(error) => {
                tracing::warn!("session « écran » : {error}");
                Some(self.lose_screen().await)
            }
        };
        // Partage arrêté par le serveur : sa source n'est plus suivie.
        if let Some(screen) = self.share.screen.as_mut()
            && !screen.share.is_sharing()
        {
            screen.ended = None;
        }
        match event {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Sources du sélecteur du client, listées hors du moteur. Nouvelle
    /// génération : la réponse d'un listage abandonné est écartée.
    fn list_sources(&mut self) {
        self.share.generation += 1;
        let Some(backend) = self.share.backend.clone() else {
            let _ = self
                .share
                .inbox
                .send(Wake::Listed(self.share.generation, Some(Vec::new())));
            return;
        };
        let generation = self.share.generation;
        let inbox = self.share.inbox.clone();
        tokio::spawn(async move {
            let sources = tokio::task::spawn_blocking(move || backend.picker.sources())
                .await
                .unwrap_or(Some(Vec::new()));
            let _ = inbox.send(Wake::Listed(generation, sources));
        });
    }

    /// Choix de la source et démarrage de sa capture, hors du moteur : le
    /// sélecteur du système attend l'utilisateur.
    fn open_source(&mut self, choice: Option<SourceKey>, quality: ShareQuality) {
        self.share.generation += 1;
        let generation = self.share.generation;
        let inbox = self.share.inbox.clone();
        let Some(backend) = self.share.backend.clone() else {
            let unavailable = PickError::Unavailable(crate::media::UnavailableReason::NotSupported);
            let _ = inbox.send(Wake::Opened(generation, Err(unavailable)));
            return;
        };
        let interrupted = ShareLabel::PickerInterrupted.text(self.model.lang());
        tokio::spawn(async move {
            let result = open(backend, choice, quality, interrupted).await;
            let _ = inbox.send(Wake::Opened(generation, result));
        });
    }

    /// Relie la source annoncée à la session `screen` (F117).
    async fn begin_share(&mut self, server: ServerId) -> Option<ShareEvent> {
        let Some(prepared) = self.share.prepared.take() else {
            return Some(ShareEvent::BeginFailed(ShareLabel::SourceLost.translated()));
        };
        let cap = self
            .manager
            .state(server)
            .map(|state| state.share_max_bitrate());
        let (Some(cap), Ok(())) = (cap, self.ensure_screen(server).await) else {
            release(prepared);
            return Some(ShareEvent::BeginFailed(
                ShareLabel::VideoLinkFailed.translated(),
            ));
        };
        let screen = self.share.screen.as_mut()?;
        match screen.share.start_sharing(prepared, cap).await {
            Ok(offer) => {
                screen.ended = screen.share.source_ended();
                self.send_offer(offer).await
            }
            Err(error) => Some(ShareEvent::BeginFailed(media(&error))),
        }
    }

    /// Coupe l'image montrée et envoie `watch_share` (F120).
    async fn request_watch(&mut self, server: ServerId, sharer: UserId) -> Option<ShareEvent> {
        if self.ensure_screen(server).await.is_err() {
            return Some(ShareEvent::SessionLost);
        }
        self.share.hide();
        let screen = self.share.screen.as_mut()?;
        match screen.share.request_watch(sharer).await {
            Ok(message) => {
                let purpose = Purpose::Share(ShareRequest::Watch(sharer));
                self.request(server, message, purpose);
                None
            }
            Err(error) => {
                tracing::warn!("session « écran » : {error}");
                Some(self.lose_screen().await)
            }
        }
    }

    /// Décode et publie le partage accepté.
    async fn view_share(&mut self, server: ServerId, sharer: UserId) -> Option<ShareEvent> {
        let failed = |why: ShareLabel| Some(ShareEvent::ViewFailed(why.translated()));
        let Some(backend) = self.share.backend.clone() else {
            return failed(ShareLabel::NoDecoder);
        };
        let decoder = match tokio::task::spawn_blocking(move || backend.codecs.decoder()).await {
            Ok(Ok(decoder)) => decoder,
            Ok(Err(error)) => return Some(ShareEvent::ViewFailed(media(&error))),
            Err(_) => return failed(ShareLabel::DecoderInterrupted),
        };
        let audio = self.bridge.share_audio();
        let screen = self
            .share
            .screen
            .as_mut()
            .filter(|screen| screen.server == server)?;
        match screen.share.watch(sharer, decoder, audio).await {
            Ok(offer) => {
                if let Some(frames) = screen.share.frames() {
                    self.share.show(frames);
                }
                self.send_offer(offer).await
            }
            Err(error) => Some(ShareEvent::ViewFailed(media(&error))),
        }
    }

    /// Ouvre la session `screen` sur ce serveur, si besoin.
    async fn ensure_screen(&mut self, server: ServerId) -> Result<(), ()> {
        if self
            .share
            .screen
            .as_ref()
            .is_some_and(|screen| screen.server == server)
        {
            return Ok(());
        }
        self.share.close_screen().await;
        let local_ip = self.manager.local_ip(server).ok_or(())?;
        let me = self.manager.state(server).ok_or(())?.user_id();
        match ScreenShare::open(local_ip, me).await {
            Ok(share) => {
                self.share.screen = Some(Screen::new(server, share));
                Ok(())
            }
            Err(error) => {
                tracing::warn!("ouverture de la session « écran » impossible : {error}");
                Err(())
            }
        }
    }

    /// Envoie l'offre rendue par la chaîne et la lui signale.
    async fn send_offer(&mut self, offer: Option<ClientMessage>) -> Option<ShareEvent> {
        let offer = offer?;
        let server = self.share.screen.as_ref()?.server;
        match self.manager.screen_offer(server, offer).await {
            Ok(request) => {
                self.share.screen.as_mut()?.share.offer_sent(request);
                None
            }
            Err(error) => {
                tracing::warn!("offre « écran » non envoyée : {error}");
                Some(self.lose_screen().await)
            }
        }
    }

    /// La session ne peut plus servir : fermée, et dite perdue.
    async fn lose_screen(&mut self) -> ShareEvent {
        self.share.close_screen().await;
        ShareEvent::SessionLost
    }
}

/// Choix de la source, puis encodeur et capture : tout ce qui bloque
/// passe hors des tâches Tokio.
async fn open(
    backend: super::ShareBackend,
    choice: Option<SourceKey>,
    quality: ShareQuality,
    interrupted: &'static str,
) -> Result<PreparedShare, PickError> {
    let (done, picked) = oneshot::channel();
    let picker = backend.picker;
    let asked = tokio::task::spawn_blocking(move || {
        picker.pick(
            choice,
            Box::new(move |result| {
                let _ = done.send(result);
            }),
        );
    })
    .await;
    let interrupted = || PickError::Failed(interrupted.to_owned());
    asked.map_err(|_| interrupted())?;
    let picked = picked.await.map_err(|_| interrupted())??;
    let codecs = backend.codecs;
    let encoder = match tokio::task::spawn_blocking(move || codecs.encoder()).await {
        Ok(Ok(encoder)) => encoder,
        Ok(Err(error)) => {
            release(picked);
            return Err(PickError::Failed(error.to_string()));
        }
        Err(_) => {
            release(picked);
            return Err(interrupted());
        }
    };
    let inputs = ShareInputs {
        screen: picked.video,
        audio: picked.audio,
        encoder,
        quality,
    };
    PreparedShare::start(inputs)
        .await
        .map_err(|error| PickError::Failed(error.to_string()))
}

/// Échec de la chaîne de partage, dans chaque langue.
fn media(error: &MediaError) -> Translated {
    Translated::new(|lang| ErrorText::Media(error).text(lang))
}
