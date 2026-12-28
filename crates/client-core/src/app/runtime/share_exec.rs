//! Screen share effects executed by the engine: source choice,
//! `screen` session of the active voice, outgoing and watched share, SDP offers and
//! server messages for the chain (F117–F125).

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, VideoLimits, VideoViews};
use tokio::sync::oneshot::{self, error::TryRecvError};

use super::Engine;
use super::share::{Screen, Wake, release};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::model::ShareEvent;
use crate::i18n::{ErrorText, ShareLabel, Translated};
use crate::media::{
    MediaError, PickError, PickRequest, PickedShare, PreparedShare, ScreenShare, ShareInputs,
    ShareQuality, SourcePicker, VideoId,
};
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::WantedOfMine;

impl Engine {
    /// Executes a share effect; returns the effects that follow from it.
    pub(super) async fn share_command(&mut self, command: ShareCommand) -> Vec<Command> {
        let event = match command {
            ShareCommand::Open { request, quality } => {
                self.open_source(request, quality);
                None
            }
            ShareCommand::Recapture(quality) => {
                self.recapture(quality);
                None
            }
            ShareCommand::Discard => {
                self.share.discard();
                None
            }
            ShareCommand::DropPreview => {
                self.share.drop_preview();
                None
            }
            ShareCommand::Announce(audio) => {
                self.share.announce(audio);
                None
            }
            ShareCommand::Begin(server) => self.begin_share(server).await,
            ShareCommand::Replace => Some(self.share.replace_source().await),
            ShareCommand::KeepCurrent => {
                self.share.keep_current();
                None
            }
            ShareCommand::Resume(server) => self.resume_share(server).await,
            ShareCommand::StopSending => {
                self.share.stop_sharing().await;
                None
            }
            ShareCommand::Sound(sound) => {
                self.share.sound.set(sound);
                None
            }
            ShareCommand::Webcam(command) => self.webcam_command(command).await,
            ShareCommand::Receive { server, views } => self.receive_views(server, &views).await,
            ShareCommand::Unwatch => match self.share.screen.as_ref().map(|open| open.server) {
                Some(server) => self.receive_views(server, &VideoViews::default()).await,
                None => None,
            },
            ShareCommand::Hide(hidden) => {
                self.share.hide(&hidden);
                None
            }
            ShareCommand::Close => {
                self.share.close().await;
                None
            }
        };
        match event {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Sends a request. A list of views is followed by the offer of the tracks
    /// it still needs, never sent before it: the server refuses the offer of
    /// someone who neither shares nor watches anything.
    pub(super) async fn request_then_offer(
        &mut self,
        server: ServerId,
        message: ClientMessage,
        purpose: Purpose,
    ) -> Vec<Command> {
        let views = matches!(purpose, Purpose::Share(ShareRequest::Views(_)));
        self.request(server, message, purpose);
        let screen = self.share.screen.as_mut();
        let Some(screen) = screen.filter(|screen| views && screen.server == server) else {
            return Vec::new();
        };
        let event = match screen.share.offer_views().await {
            Ok(offer) => self.send_offer(offer).await,
            Err(error) => {
                tracing::warn!("\"screen\" session: {error}");
                Some(self.lose_screen().await)
            }
        };
        match event {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Share chain wake-up.
    pub(super) async fn share_wake(&mut self, wake: Wake) -> Vec<Command> {
        let audio = self.bridge.share_audio();
        match self.share.wake(wake, audio).await {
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
        // A watched video may have stopped.
        self.share.show_videos();
        self.share.show_cameras();
        // Video stopped by the server: its source is no longer followed.
        if let Some(screen) = self.share.screen.as_mut() {
            screen.ended.take_if(|_| !screen.share.is_sharing());
            screen.camera_ended.take_if(|_| !screen.share.is_filming());
        }
        match event {
            Some(event) => self.model.share_event(event, &self.manager),
            None => Vec::new(),
        }
    }

    /// Source choice and start of its capture, outside the engine: the
    /// system picker waits for the user.
    fn open_source(&mut self, request: PickRequest, quality: ShareQuality) {
        let (generation, abandoned) = self.share.start_picking();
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

    /// Captures the source of the preview again in another quality, next to
    /// the capture it replaces: that of the launcher, or the one that is
    /// shared.
    fn recapture(&mut self, quality: ShareQuality) {
        let source = self.share.same_source();
        let (generation, _abandoned) = self.share.start_picking();
        let inbox = self.share.inbox.clone();
        tokio::spawn(async move {
            let result = match source {
                Some(source) => PreparedShare::start_again(source, quality)
                    .await
                    .map_err(|error| PickError::Failed(error.to_string())),
                None => Err(PickError::Gone),
            };
            let _ = inbox.send(Wake::Opened(generation, result));
        });
    }

    /// Links the announced source to the `screen` session (F117).
    async fn begin_share(&mut self, server: ServerId) -> Option<ShareEvent> {
        let Some(prepared) = self.share.announced.take() else {
            return Some(ShareEvent::BeginFailed(ShareLabel::SourceLost.translated()));
        };
        // A viewer may have come between the announcement and now.
        let terms = self.video_terms(server);
        let (Some((limits, wanted)), Ok(())) = (terms, self.ensure_screen(server).await) else {
            release(prepared);
            return Some(ShareEvent::BeginFailed(
                ShareLabel::VideoLinkFailed.translated(),
            ));
        };
        let screen = self.share.screen.as_mut()?;
        let started = screen.share.start_sharing(prepared, limits, wanted.share);
        match started.await {
            Ok(offer) => {
                screen.ended = screen.share.source_ended();
                screen.sent = None;
                self.send_offer(offer).await
            }
            Err(error) => Some(ShareEvent::BeginFailed(media(&error))),
        }
    }

    /// The session was lost under the share and the webcam: they go on with a
    /// new one (F476).
    async fn resume_share(&mut self, server: ServerId) -> Option<ShareEvent> {
        let terms = self.video_terms(server);
        let (Some((limits, wanted)), Ok(())) = (terms, self.ensure_screen(server).await) else {
            return Some(ShareEvent::SessionLost);
        };
        let screen = self.share.screen.as_mut()?;
        let paused = self.share.paused.take()?;
        match screen.share.resume(paused, limits, wanted).await {
            Ok(offer) => {
                screen.ended = screen.share.source_ended();
                screen.camera_ended = screen.share.camera_ended();
                self.send_offer(offer).await
            }
            Err((paused, error)) => {
                tracing::warn!("videos not resumed: {error}");
                self.share.paused = Some(paused);
                Some(self.lose_screen().await)
            }
        }
    }

    /// Limits of the server and versions someone receives, now.
    fn video_terms(&self, server: ServerId) -> Option<(VideoLimits, WantedOfMine)> {
        let state = self.manager.state(server)?;
        Some((state.video_limits(), state.wanted_of_mine().clone()))
    }

    /// Receives these views and no other, on an open session: what does not
    /// change goes on, what goes away is freed, and the decoders of what
    /// arrives open outside the engine. The offer, if any, follows the
    /// request ([`Self::request_then_offer`]).
    async fn receive_views(&mut self, server: ServerId, views: &VideoViews) -> Option<ShareEvent> {
        if self.ensure_screen(server).await.is_err() {
            return Some(ShareEvent::SessionLost);
        }
        let screen = self.share.screen.as_mut()?;
        let added = match screen.share.receive(views).await {
            Ok(added) => added,
            Err(error) => {
                tracing::warn!("\"screen\" session: {error}");
                return Some(self.lose_screen().await);
            }
        };
        self.share.show_videos();
        for view in added {
            let Some(backend) = &self.share.backend else {
                let error = ShareLabel::NoDecoder.translated();
                return Some(ShareEvent::ViewFailed(VideoId::of(&view), error));
            };
            self.share.open_decoder(Arc::clone(&backend.codecs), view);
        }
        None
    }

    /// Opens the `screen` session on this server, if needed.
    pub(super) async fn ensure_screen(&mut self, server: ServerId) -> Result<(), ()> {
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
    pub(super) async fn send_offer(&mut self, offer: Option<ClientMessage>) -> Option<ShareEvent> {
        let offer = offer?;
        let server = self.share.screen.as_ref()?.server;
        match self.manager.screen_offer(server, offer).await {
            Ok(request) => {
                self.share.screen.as_mut()?.share.offer_sent(request);
                None
            }
            // The server is lost with the session: that is said on its own, and
            // everything then closes. Not a video link to try again (F561).
            Err(RequestError::NotConnected) => {
                self.share.lose_screen().await;
                None
            }
            Err(error) => {
                tracing::warn!("\"screen\" offer not sent: {error}");
                Some(self.lose_screen().await)
            }
        }
    }

    /// The session can no longer be used: closed, and reported lost.
    pub(super) async fn lose_screen(&mut self) -> ShareEvent {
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
pub(super) fn media(error: &MediaError) -> Translated {
    Translated::new(|lang| ErrorText::Media(error).text(lang))
}
