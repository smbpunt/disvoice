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

mod source;

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::VideoView;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Interval, MissedTickBehavior};

use super::launcher::{LauncherDriver, LauncherWake};
use super::own_images::OwnImages;
use super::share_videos::{VideoPublisher, WatchedVideos};
use super::webcam::{CameraWake, WebcamDriver};
use crate::app::model::{ShareEvent, WebcamEvent};
use crate::media::{
    CameraSystem, MediaError, PausedVideos, PickError, PreparedShare, ScreenShare, SendState,
    SoundSwitch, SourceEnd, SourceEnding, SourcePicker, VideoCodecs, VideoId, ViewDecoder,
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
    /// Cameras; `None`: no webcam on this system.
    pub cameras: Option<Arc<dyn CameraSystem>>,
}

/// What wakes the chain.
pub(super) enum Wake {
    /// Something for the launcher.
    Launcher(LauncherWake),
    /// Source opened (or failure) for the choice of this generation.
    Opened(u64, Result<PreparedShare, PickError>),
    /// New state of the `screen` session.
    Connection(Link),
    /// The shared source stopped by itself.
    SourceEnded(SourceEnd),
    /// What becomes of a camera.
    Camera(CameraWake),
    /// Poll of the send states.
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
    pub(super) ended: Option<SourceEnding>,
    /// Same for the camera of the webcam.
    pub(super) camera_ended: Option<SourceEnding>,
    /// Last send state of the share returned to the model.
    pub(super) sent: Option<SendState>,
    /// Same for the webcam.
    pub(super) filmed: Option<SendState>,
}

impl Screen {
    pub(super) fn new(server: ServerId, share: ScreenShare) -> Self {
        Self {
            server,
            connected: share.connection_state(),
            share,
            up: false,
            ended: None,
            camera_ended: None,
            sent: None,
            filmed: None,
        }
    }

    /// What has changed since the last poll; the webcam waits for the next one
    /// if both have.
    fn new_send_state(&mut self) -> Option<ShareEvent> {
        let share = self.share.send_state();
        if share.is_some() && share != self.sent {
            self.sent = share;
            return share.map(ShareEvent::SendState);
        }
        let webcam = self.share.webcam_state();
        if webcam.is_some() && webcam != self.filmed {
            self.filmed = webcam;
            return webcam.map(|state| ShareEvent::Webcam(WebcamEvent::SendState(state)));
        }
        None
    }
}

/// Share chain held by the engine.
pub(super) struct ShareDriver {
    pub(super) backend: Option<ShareBackend>,
    pub(super) screen: Option<Screen>,
    /// Source of the launcher, seen in its preview alone.
    pub(super) prepared: Option<PreparedShare>,
    /// Its end, followed as long as it lasts.
    pub(super) source_ended: Option<SourceEnding>,
    /// Source shared, waiting for the `ack` of `start_share`.
    pub(super) announced: Option<PreparedShare>,
    pub(super) launcher: LauncherDriver,
    /// My own share in the call view (F459).
    pub(super) own: OwnImages,
    /// Outgoing videos whose session was lost, until the next one (F476).
    pub(super) paused: Option<PausedVideos>,
    pub(super) webcam: WebcamDriver,
    /// What the viewers of my shares hear.
    pub(super) sound: SoundSwitch,
    /// Number of the source choice in progress.
    generation: u64,
    /// Held as long as that choice is wanted: dropped, its capture never
    /// starts (F448).
    picking: Option<oneshot::Sender<()>>,
    pub(super) inbox: mpsc::UnboundedSender<Wake>,
    wakes: mpsc::UnboundedReceiver<Wake>,
    videos: VideoPublisher,
    tick: Interval,
}

impl ShareDriver {
    /// Chain at rest; the decoder check starts in a background task.
    pub(super) fn new(backend: Option<ShareBackend>) -> (Self, WatchedVideos) {
        let (inbox, wakes) = mpsc::unbounded_channel();
        let (videos, feeds) = VideoPublisher::new();
        let mut tick = tokio::time::interval(SEND_STATE_POLL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let cameras = backend.as_ref().and_then(|share| share.cameras.clone());
        let driver = Self {
            backend,
            screen: None,
            prepared: None,
            source_ended: None,
            announced: None,
            launcher: LauncherDriver::new(inbox.clone()),
            own: OwnImages::default(),
            paused: None,
            webcam: WebcamDriver::new(cameras, inbox.clone()),
            sound: SoundSwitch::default(),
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
        let sending = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.share.is_sharing() || screen.share.is_filming());
        let screen = self.screen.as_mut();
        let (connected, ended, camera_ended) = match screen {
            Some(screen) => (
                Some(&mut screen.connected),
                screen.ended.as_mut(),
                screen.camera_ended.as_mut(),
            ),
            None => (None, None, None),
        };
        tokio::select! {
            Some(wake) = self.wakes.recv() => wake,
            state = changed(connected) => Wake::Connection(state),
            why = followed_end(ended) => Wake::SourceEnded(why),
            _ = followed_end(self.source_ended.as_mut()) => {
                Wake::Launcher(LauncherWake::SourceEnded)
            }
            _ = followed_end(camera_ended) => Wake::Camera(CameraWake::CameraEnded),
            () = self.webcam.preview_ended() => Wake::Camera(CameraWake::PreviewEnded),
            _ = self.tick.tick(), if sending => Wake::Tick,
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
            Wake::Launcher(wake) => self.launcher_wake(wake).map(ShareEvent::Launcher),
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
            Wake::SourceEnded(why) => {
                self.screen.as_mut()?.ended = None;
                Some(ShareEvent::SourceEnded(why))
            }
            Wake::Camera(wake) => self.camera_wake(wake).await.map(ShareEvent::Webcam),
            Wake::Decoder(available) => Some(ShareEvent::WatchSupport(available)),
            Wake::DecoderOpened(view, opened) => self.decoder_opened(&view, opened, audio).await,
            #[cfg(test)]
            Wake::LoseSession => {
                crate::media::lose(self.screen.as_ref()?.share.session()).await;
                None
            }
            Wake::Tick => self.screen.as_mut()?.new_send_state(),
        }
    }

    /// Nothing is waited for any more: a source or a camera that has just opened
    /// is released with the answer that brought it.
    pub(super) fn give_up_wakes(&mut self) {
        self.wakes.close();
        while self.wakes.try_recv().is_ok() {}
    }

    /// Publishes the images of what the session receives now, to call after
    /// each change.
    pub(super) fn show_videos(&mut self) {
        let screen = self.screen.as_ref();
        let videos = screen.map(|screen| screen.share.videos());
        self.videos.show(videos.unwrap_or_default());
    }

    /// These watched videos are drawn nowhere.
    pub(super) fn hide(&mut self, hidden: &[VideoId]) {
        if let Some(screen) = &mut self.screen {
            screen.share.hide(hidden);
        }
    }

    /// Closes everything: session, sources and cameras.
    pub(super) async fn close(&mut self) {
        self.discard();
        self.drop_announced();
        self.webcam.release();
        self.close_screen().await;
    }

    /// Closes the `screen` session and everything that depends on it.
    pub(super) async fn close_screen(&mut self) {
        self.lose_screen().await;
        self.stop_paused().await;
    }

    /// Closes a `screen` session that can no longer be used; the outgoing
    /// videos wait for the next one, their sources still captured (F476).
    pub(super) async fn lose_screen(&mut self) {
        let screen = self.screen.take();
        self.show_videos();
        if let Some(screen) = screen
            && let Some(paused) = screen.share.close_keeping_videos().await
        {
            self.paused = Some(paused);
        }
        self.show_cameras();
    }

    /// Stops the videos that were waiting for a session, if any.
    async fn stop_paused(&mut self) {
        if let Some(paused) = self.paused.take() {
            paused.stop().await;
        }
        self.show_cameras();
    }

    /// Stops the outgoing share, linked or only announced, its session there
    /// or not; a webcam goes on.
    pub(super) async fn stop_sharing(&mut self) {
        self.drop_announced();
        if let Some(paused) = self.paused.take() {
            self.paused = paused.without_share().await;
        }
        if let Some(screen) = &mut self.screen {
            screen.share.stop_sharing().await;
            screen.ended = None;
        }
    }
}

impl Drop for ShareDriver {
    fn drop(&mut self) {
        let held = [self.prepared.take(), self.announced.take()];
        held.into_iter().flatten().for_each(release);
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

/// End of a source; waits forever otherwise.
pub(super) async fn followed_end(ended: Option<&mut SourceEnding>) -> SourceEnd {
    let Some(ended) = ended else {
        return std::future::pending().await;
    };
    let said = ended.wait_for(Option::is_some).await;
    match said.ok().and_then(|why| *why) {
        Some(why) => why,
        // Source dropped: nothing left to follow.
        None => std::future::pending().await,
    }
}
