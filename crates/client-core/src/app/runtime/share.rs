//! Engine screen share chain (F117–F125): the `screen` session
//! ([`ScreenShare`]) of the active voice, the source opened before the announcement and
//! the images of the watched videos, published for the interface
//! ([`super::share_videos`]). Thin layer: the model decides ([`crate::app::command::ShareCommand`]), this module
//! executes and returns what arrives ([`ShareEvent`]).
//!
//! Choosing the source and opening the capture can take
//! seconds (system picker): they run outside the engine, and their
//! result comes back through a mailbox, marked with a generation
//! number to discard that of a choice abandoned in the meantime.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::VideoView;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Interval, MissedTickBehavior};

use super::share_videos::{VideoFeeds, VideoPublisher};
use crate::app::model::ShareEvent;
use crate::media::{
    MediaError, PausedShare, PickError, PreparedShare, ScreenShare, SendState, SourceOption,
    SourcePicker, VideoCodecs, ViewDecoder,
};
use crate::servers::ServerId;
use crate::voice::IncomingFrame;

/// Poll of the outgoing share's send state (F125).
const SEND_STATE_POLL: Duration = Duration::from_millis(500);

/// What the system provides to screen share (F117, F129):
/// implemented by `disvoice-platform`, or by fakes in tests.
#[derive(Clone)]
pub struct ShareBackend {
    /// Availability and source choice.
    pub picker: Arc<dyn SourcePicker>,
    /// H.264 encoder and decoder.
    pub codecs: Arc<dyn VideoCodecs>,
}

/// What wakes the chain.
pub(super) enum Wake {
    /// Sources listed for the choice of this generation.
    Listed(u64, Option<Vec<SourceOption>>),
    /// Source opened (or failure) for the choice of this generation.
    Opened(u64, Result<PreparedShare, PickError>),
    /// New state of the `screen` session.
    Connection(Link),
    /// The shared source stopped by itself.
    SourceEnded,
    /// Poll of the send state.
    Tick,
    /// Can a decoder be created (checked at launch)?
    Decoder(bool),
    /// The decoder of this view is open, or could not be.
    DecoderOpened(VideoView, Result<ViewDecoder, MediaError>),
    /// Cuts the `screen` session under the chain, like an ICE loss
    /// (tests).
    #[cfg(test)]
    LoseSession,
}

/// State of the `screen` session as seen by the chain.
pub(super) enum Link {
    /// Established.
    Up,
    /// Not (or no longer) established, the session loop still runs.
    Down,
    /// Session loop ended (ICE failure, closing).
    Ended,
}

/// `screen` session open and what is followed of it.
pub(super) struct Screen {
    pub(super) server: ServerId,
    pub(super) share: ScreenShare,
    connected: watch::Receiver<bool>,
    up: bool,
    /// End of the outgoing share's source, followed as long as it goes out.
    pub(super) ended: Option<watch::Receiver<bool>>,
    /// Last send state returned to the model.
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

/// Share chain held by the engine.
pub(super) struct ShareDriver {
    pub(super) backend: Option<ShareBackend>,
    pub(super) screen: Option<Screen>,
    /// Source opened, not yet linked to the session.
    pub(super) prepared: Option<PreparedShare>,
    /// Outgoing share whose session was lost, until the next one (F476).
    pub(super) paused: Option<PausedShare>,
    /// Number of the source choice in progress.
    pub(super) generation: u64,
    /// Held as long as that choice is wanted: dropped, its capture never
    /// starts (F448).
    pub(super) picking: Option<oneshot::Sender<()>>,
    pub(super) inbox: mpsc::UnboundedSender<Wake>,
    wakes: mpsc::UnboundedReceiver<Wake>,
    videos: VideoPublisher,
    tick: Interval,
}

impl ShareDriver {
    /// Chain at rest; the decoder check starts in a background task.
    pub(super) fn new(backend: Option<ShareBackend>) -> (Self, VideoFeeds) {
        let (inbox, wakes) = mpsc::unbounded_channel();
        let (videos, feeds) = VideoPublisher::new();
        let mut tick = tokio::time::interval(SEND_STATE_POLL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let driver = Self {
            backend,
            screen: None,
            prepared: None,
            paused: None,
            generation: 0,
            picking: None,
            inbox,
            wakes,
            videos,
            tick,
        };
        driver.check_decoder();
        (driver, feeds)
    }

    /// Checks outside the engine that a decoder is created (F129); the response
    /// arrives as a wake-up.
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

    /// Next wake-up; never ends without a cause.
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

    /// Handles a wake-up; returns what the model must know. `audio`: where the
    /// sound of a share goes.
    pub(super) async fn wake(
        &mut self,
        wake: Wake,
        audio: mpsc::Sender<IncomingFrame>,
    ) -> Option<ShareEvent> {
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
            // Not yet established: nothing lost; the end of the loop
            // (`Ended`) will say the failure.
            Wake::Connection(Link::Down) if !self.screen.as_ref()?.up => None,
            Wake::Connection(Link::Down | Link::Ended) => {
                self.lose_screen().await;
                Some(ShareEvent::SessionLost)
            }
            Wake::SourceEnded => {
                self.screen.as_mut()?.ended = None;
                Some(ShareEvent::SourceEnded)
            }
            Wake::Decoder(available) => Some(ShareEvent::WatchSupport(available)),
            Wake::DecoderOpened(view, opened) => self.decoder_opened(&view, opened, audio).await,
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
            // Choice abandoned in the meantime.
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

    /// Abandons the choice in progress: its answer will be ignored.
    pub(super) fn next_generation(&mut self) {
        self.generation += 1;
        self.picking = None;
    }

    /// Drops the open source and discards the choice in progress.
    pub(super) fn discard(&mut self) {
        self.next_generation();
        if let Some(prepared) = self.prepared.take() {
            release(prepared);
        }
    }

    /// Publishes the images of what the session receives now, to call after
    /// each change.
    pub(super) fn show_videos(&mut self) {
        let screen = self.screen.as_ref();
        let videos = screen.map(|screen| screen.share.videos());
        self.videos.show(videos.unwrap_or_default());
    }

    /// Closes the `screen` session and everything that depends on it.
    pub(super) async fn close_screen(&mut self) {
        self.lose_screen().await;
        self.stop_paused().await;
    }

    /// Closes a `screen` session that can no longer be used; the outgoing
    /// share waits for the next one, its source still captured (F476).
    pub(super) async fn lose_screen(&mut self) {
        let screen = self.screen.take();
        self.show_videos();
        if let Some(screen) = screen
            && let Some(paused) = screen.share.close_keeping_share().await
        {
            self.paused = Some(paused);
        }
    }

    /// Stops the share that was waiting for a session, if any.
    pub(super) async fn stop_paused(&mut self) {
        if let Some(paused) = self.paused.take() {
            paused.stop().await;
        }
    }
}

impl Drop for ShareDriver {
    fn drop(&mut self) {
        if let Some(prepared) = self.prepared.take() {
            release(prepared);
        }
    }
}

/// Drops a source outside the engine: stopping the system capture can
/// take time.
pub(super) fn release<T: Send + 'static>(source: T) {
    drop(tokio::task::spawn_blocking(move || drop(source)));
}

/// Next state change of the session; waits forever without a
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

/// End of the outgoing share's source; waits forever otherwise.
async fn source_end(ended: Option<&mut watch::Receiver<bool>>) {
    let Some(ended) = ended else {
        return std::future::pending().await;
    };
    if ended.wait_for(|ended| *ended).await.is_err() {
        // Share stopped: nothing left to follow.
        std::future::pending::<()>().await;
    }
}
