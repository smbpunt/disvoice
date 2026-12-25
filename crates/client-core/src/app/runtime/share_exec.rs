//! Screen share effects executed by the engine: source choice,
//! `screen` session of the active voice, outgoing and watched share, SDP offers and
//! server messages for the chain (F117–F125).

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, UserId, VideoBitrate, VideoKind, WantedVersions};
use tokio::sync::oneshot::{self, error::TryRecvError};

use super::Engine;
use super::share::{Screen, Wake, release};
use crate::app::command::{Command, ShareCommand};
use crate::app::model::ShareEvent;
use crate::i18n::{ErrorText, ShareLabel, Translated};
use crate::media::{
    MediaError, PickError, PickRequest, PickedShare, PreparedShare, ScreenShare, ShareInputs,
    ShareQuality, SourcePicker,
};
use crate::servers::{ServerEvent, ServerEventKind, ServerId};

impl Engine {
    /// Executes a share effect; returns the effects that follow from it.
    pub(super) async fn share_command(&mut self, command: ShareCommand) -> Vec<Command> {
        let event = match command {
            ShareCommand::ListSources => {
                self.list_sources();
                None
            }
            ShareCommand::Open { request, quality } => {
                self.open_source(request, quality);
                None
            }
            ShareCommand::Discard => {
                self.share.discard();
                None
            }
            ShareCommand::Begin(server) => self.begin_share(server).await,
            ShareCommand::Resume(server) => self.resume_share(server).await,
            ShareCommand::StopSending => {
                self.share.stop_paused().await;
                if let Some(screen) = self.share.screen.as_mut() {
                    screen.share.stop_sharing().await;
                    screen.ended = None;
                }
                None
            }
            ShareCommand::AwaitView(server) => self.await_view(server).await,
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

    /// Share chain wake-up.
    pub(super) async fn share_wake(&mut self, wake: Wake) -> Vec<Command> {
        match self.share.wake(wake).await {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Server message for the chain: SDP answer, refusal of an
    /// offer, ceiling, end of a share.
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
                tracing::warn!("\"screen\" session: {error}");
                Some(self.lose_screen().await)
            }
        };
        // Share stopped by the server: its source is no longer followed.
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

    /// Sources of the client's picker, listed outside the engine. New
    /// generation: the response of an abandoned listing is discarded.
    fn list_sources(&mut self) {
        self.share.next_generation();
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

    /// Source choice and start of its capture, outside the engine: the
    /// system picker waits for the user.
    fn open_source(&mut self, request: PickRequest, quality: ShareQuality) {
        self.share.next_generation();
        let (picking, abandoned) = oneshot::channel();
        self.share.picking = Some(picking);
        let generation = self.share.generation;
        let inbox = self.share.inbox.clone();
        let Some(backend) = self.share.backend.clone() else {
            let unavailable = PickError::Unavailable(crate::media::UnavailableReason::NotSupported);
            let _ = inbox.send(Wake::Opened(generation, Err(unavailable)));
            return;
        };
        let interrupted = ShareLabel::PickerInterrupted.text(self.model.lang());
        tokio::spawn(async move {
            let result = open(backend, (request, quality), abandoned, interrupted).await;
            let _ = inbox.send(Wake::Opened(generation, result));
        });
    }

    /// Links the announced source to the `screen` session (F117).
    async fn begin_share(&mut self, server: ServerId) -> Option<ShareEvent> {
        let Some(prepared) = self.share.prepared.take() else {
            return Some(ShareEvent::BeginFailed(ShareLabel::SourceLost.translated()));
        };
        // A viewer may have come between the announcement and now.
        let terms = self.share_terms(server);
        let (Some((cap, wanted)), Ok(())) = (terms, self.ensure_screen(server).await) else {
            release(prepared);
            return Some(ShareEvent::BeginFailed(
                ShareLabel::VideoLinkFailed.translated(),
            ));
        };
        let screen = self.share.screen.as_mut()?;
        match screen.share.start_sharing(prepared, cap, wanted).await {
            Ok(offer) => {
                screen.ended = screen.share.source_ended();
                self.send_offer(offer).await
            }
            Err(error) => Some(ShareEvent::BeginFailed(media(&error))),
        }
    }

    /// The session was lost under the share: it goes on with a new one (F476).
    async fn resume_share(&mut self, server: ServerId) -> Option<ShareEvent> {
        let terms = self.share_terms(server);
        let (Some((cap, wanted)), Ok(())) = (terms, self.ensure_screen(server).await) else {
            return Some(ShareEvent::SessionLost);
        };
        let screen = self.share.screen.as_mut()?;
        let paused = self.share.paused.take()?;
        match screen.share.resume_sharing(paused, cap, wanted).await {
            Ok(offer) => {
                screen.ended = screen.share.source_ended();
                self.send_offer(offer).await
            }
            Err((paused, error)) => {
                tracing::warn!("share not resumed: {error}");
                self.share.paused = Some(paused);
                Some(self.lose_screen().await)
            }
        }
    }

    /// Ceiling of the server and versions someone receives, now.
    fn share_terms(&self, server: ServerId) -> Option<(VideoBitrate, WantedVersions)> {
        let state = self.manager.state(server)?;
        let wanted = state.wanted_versions(VideoKind::Share).clone();
        Some((state.share_max_bitrate(), wanted))
    }

    /// Cuts the shown image, on an open session, before the list of views
    /// that changes it (F120).
    async fn await_view(&mut self, server: ServerId) -> Option<ShareEvent> {
        if self.ensure_screen(server).await.is_err() {
            return Some(ShareEvent::SessionLost);
        }
        self.share.hide();
        let screen = self.share.screen.as_mut()?;
        match screen.share.await_view().await {
            Ok(()) => None,
            Err(error) => {
                tracing::warn!("\"screen\" session: {error}");
                Some(self.lose_screen().await)
            }
        }
    }

    /// Decodes and publishes the accepted share.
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

    /// Opens the `screen` session on this server, if needed.
    async fn ensure_screen(&mut self, server: ServerId) -> Result<(), ()> {
        if self
            .share
            .screen
            .as_ref()
            .is_some_and(|screen| screen.server == server)
        {
            return Ok(());
        }
        // That of another server. Without one, a share may be waiting for the
        // session opened here.
        if self.share.screen.is_some() {
            self.share.close_screen().await;
        }
        let local_ip = self.manager.local_ip(server).ok_or(())?;
        let me = self.manager.state(server).ok_or(())?.user_id();
        match ScreenShare::open(local_ip, me).await {
            Ok(share) => {
                self.share.screen = Some(Screen::new(server, share));
                Ok(())
            }
            Err(error) => {
                tracing::warn!("opening the \"screen\" session impossible: {error}");
                Err(())
            }
        }
    }

    /// Sends the offer returned by the chain and signals it to it.
    async fn send_offer(&mut self, offer: Option<ClientMessage>) -> Option<ShareEvent> {
        let offer = offer?;
        let server = self.share.screen.as_ref()?.server;
        match self.manager.screen_offer(server, offer).await {
            Ok(request) => {
                self.share.screen.as_mut()?.share.offer_sent(request);
                None
            }
            Err(error) => {
                tracing::warn!("\"screen\" offer not sent: {error}");
                Some(self.lose_screen().await)
            }
        }
    }

    /// The session can no longer be used: closed, and reported lost.
    async fn lose_screen(&mut self) -> ShareEvent {
        self.share.lose_screen().await;
        ShareEvent::SessionLost
    }
}

/// Answer of the picker, however long the user takes; `None` if it never
/// comes.
async fn pick(
    picker: Arc<dyn SourcePicker>,
    request: PickRequest,
) -> Option<Result<PickedShare, PickError>> {
    let (done, picked) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        picker.pick(
            request,
            Box::new(move |result| {
                let _ = done.send(result);
            }),
        );
    })
    .await
    .ok()?;
    picked.await.ok()
}

/// Source choice, then codec check and capture: everything that blocks
/// goes outside the Tokio tasks. A choice `abandoned` before its capture
/// starts never starts it, however late it arrives (F448).
async fn open(
    backend: super::ShareBackend,
    (request, quality): (PickRequest, ShareQuality),
    mut abandoned: oneshot::Receiver<()>,
    interrupted: &'static str,
) -> Result<PreparedShare, PickError> {
    let interrupted = || PickError::Failed(interrupted.to_owned());
    let picked = tokio::select! {
        biased;
        // The answer is no longer awaited: a late source is dropped at once.
        _ = &mut abandoned => return Err(PickError::Cancelled),
        picked = pick(backend.picker, request) => picked.ok_or_else(interrupted)??,
    };
    // Each version opens its encoder when someone receives it (F468): one that
    // cannot open is said now, while the choice can still be changed.
    let codecs = Arc::clone(&backend.codecs);
    match tokio::task::spawn_blocking(move || codecs.encoder().map(drop)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            release(picked);
            return Err(PickError::Failed(error.to_string()));
        }
        Err(_) => {
            release(picked);
            return Err(interrupted());
        }
    }
    if abandoned.try_recv() == Err(TryRecvError::Closed) {
        release(picked);
        return Err(PickError::Cancelled);
    }
    let inputs = ShareInputs {
        screen: picked.video,
        audio: picked.audio,
        codecs: backend.codecs,
        quality,
    };
    PreparedShare::start(inputs)
        .await
        .map_err(|error| PickError::Failed(error.to_string()))
}

/// Share chain failure, in each language.
fn media(error: &MediaError) -> Translated {
    Translated::new(|lang| ErrorText::Media(error).text(lang))
}
