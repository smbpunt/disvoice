//! Cameras held by the engine (F456, F471, F476, F486): the one of the
//! launcher, the one announced to the server, and the change of definition of
//! the one that films for the channel. Openings and releases take time: they
//! run outside the engine, and an opening given up leaves its camera off.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{VideoKind, WebcamDefinition};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::Engine;
use super::share::{ShareDriver, Wake, followed_end};
use super::share_exec::media;
use crate::app::command::{WebcamChoice, WebcamCommand};
use crate::app::model::ShareEvent;
use crate::app::model::WebcamEvent;
use crate::app::model::launcher::CameraTrouble;
use crate::i18n::{ShareLabel, WebcamLabel};
use crate::media::{
    CameraSystem, Cameras, LatestFrame, MediaError, OpenCamera, Retuned, SourceEnding,
};
use crate::servers::ServerId;

/// Maximum wait, when the application closes, for the lights to go out: a
/// camera that no longer answers must not keep it open.
const RELEASE_WAIT: Duration = Duration::from_secs(3);

/// Images of one's own cameras, as captured: to be mirrored on screen, never
/// before. Changes only when a camera comes or goes, not at each image.
#[derive(Debug, Clone, Default)]
pub struct CameraImages {
    /// Camera of the launcher, seen by the user alone.
    pub preview: Option<LatestFrame>,
    /// Camera that films for the channel.
    pub sent: Option<LatestFrame>,
}

/// What becomes of a camera.
pub(super) enum CameraWake {
    /// Opened for the launcher (or not), for the choice of this number.
    Opened(u64, Result<OpenCamera, MediaError>),
    /// Read in another definition (or not), for the change of this number.
    Retuned(u64, Retuned),
    /// The camera of the launcher went away.
    PreviewEnded,
    /// The one that films for the channel went away.
    CameraEnded,
}

/// Work on a camera outside the engine, given up when dropped.
struct Pending {
    turn: u64,
    task: JoinHandle<()>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Camera of the launcher and what is followed of it.
struct Previewed {
    camera: OpenCamera,
    ended: Option<SourceEnding>,
}

/// Cameras held by the engine, except the one that films for the channel: it
/// belongs to the share chain.
pub(super) struct WebcamDriver {
    cameras: Option<Cameras>,
    inbox: mpsc::UnboundedSender<Wake>,
    turn: u64,
    opening: Option<Pending>,
    preview: Option<Previewed>,
    /// Shared, waiting for the `ack` of `start_webcam`.
    announced: Option<OpenCamera>,
    retuning: Option<Pending>,
    images: watch::Sender<CameraImages>,
}

impl WebcamDriver {
    pub(super) fn new(
        system: Option<Arc<dyn CameraSystem>>,
        inbox: mpsc::UnboundedSender<Wake>,
    ) -> Self {
        Self {
            cameras: system.map(Cameras::new),
            inbox,
            turn: 0,
            opening: None,
            preview: None,
            announced: None,
            retuning: None,
            images: watch::channel(CameraImages::default()).0,
        }
    }

    pub(super) fn images(&self) -> watch::Receiver<CameraImages> {
        self.images.subscribe()
    }

    /// The camera of the launcher goes away; never ends without a cause.
    pub(super) async fn preview_ended(&mut self) {
        let preview = self.preview.as_mut();
        followed_end(preview.and_then(|preview| preview.ended.as_mut())).await;
    }

    /// Opens a camera for the launcher, instead of the previous one. `false`
    /// without cameras on this system.
    pub(super) fn open_preview(
        &mut self,
        WebcamChoice { camera, definition }: WebcamChoice,
    ) -> bool {
        self.end_preview();
        let Some(cameras) = self.cameras.clone() else {
            return false;
        };
        self.opening = Some(self.spawn(move |turn| async move {
            let opened = cameras.open(&camera, definition).await;
            CameraWake::Opened(turn, opened)
        }));
        true
    }

    /// Releases the camera of the launcher, open or not yet.
    fn end_preview(&mut self) {
        self.opening = None;
        self.preview = None;
    }

    /// Changes the definition of a camera, given back by
    /// [`CameraWake::Retuned`].
    fn retune(&mut self, camera: OpenCamera, definition: WebcamDefinition) {
        let Some(cameras) = self.cameras.clone() else {
            return;
        };
        self.retuning = Some(self.spawn(move |turn| async move {
            CameraWake::Retuned(turn, cameras.retune(camera, definition).await)
        }));
    }

    fn spawn<F>(&mut self, work: impl FnOnce(u64) -> F) -> Pending
    where
        F: Future<Output = CameraWake> + Send + 'static,
    {
        self.turn += 1;
        let (work, inbox) = (work(self.turn), self.inbox.clone());
        // An answer that finds nobody is dropped, and its camera with it.
        let task = tokio::spawn(async move {
            let _ = inbox.send(Wake::Camera(work.await));
        });
        Pending {
            turn: self.turn,
            task,
        }
    }

    /// Releases every camera held here.
    pub(super) fn release(&mut self) {
        self.end_preview();
        self.end_filming();
    }

    /// Same, for the camera of the channel alone.
    fn end_filming(&mut self) {
        self.announced = None;
        self.retuning = None;
    }

    /// Waits for every camera to be off, for a while at most.
    pub(super) fn all_off(&self) -> impl Future<Output = ()> + Send + use<> {
        let cameras = self.cameras.clone();
        async move {
            let released = async {
                if let Some(cameras) = cameras {
                    cameras.released().await;
                }
            };
            let released = tokio::time::timeout(RELEASE_WAIT, released);
            if released.await.is_err() {
                tracing::warn!("a camera is slow to release: not waited for");
            }
        }
    }
}

impl ShareDriver {
    /// Handles what a camera says.
    pub(super) async fn camera_wake(&mut self, wake: CameraWake) -> Option<WebcamEvent> {
        let event = match wake {
            CameraWake::Opened(turn, opened) => {
                let opening = &mut self.webcam.opening;
                // Dropped here otherwise: given up in the meantime.
                opening.take_if(|opening| opening.turn == turn)?;
                WebcamEvent::PreviewOpened(match opened {
                    Ok(camera) => {
                        let ended = Some(camera.ended());
                        self.webcam.preview = Some(Previewed { camera, ended });
                        Ok(())
                    }
                    Err(MediaError::Camera(error)) => Err(CameraTrouble::Refused(error)),
                    Err(error) => Err(CameraTrouble::Other(media(&error))),
                })
            }
            CameraWake::Retuned(turn, retuned) => {
                let retuning = &mut self.webcam.retuning;
                retuning.take_if(|retuning| retuning.turn == turn)?;
                match retuned {
                    Retuned::Applied(camera) => match self.film_with(camera).await {
                        Ok(()) => WebcamEvent::Changed,
                        Err(error) => WebcamEvent::CameraLost(media(&error)),
                    },
                    Retuned::Kept(camera, refusal) => match self.film_with(camera).await {
                        Ok(()) => WebcamEvent::ChangeRefused(media(&refusal)),
                        Err(error) => WebcamEvent::CameraLost(media(&error)),
                    },
                    Retuned::Lost(error) => WebcamEvent::CameraLost(media(&error)),
                }
            }
            CameraWake::PreviewEnded => {
                self.webcam.preview.as_mut()?.ended = None;
                WebcamEvent::PreviewEnded
            }
            CameraWake::CameraEnded => {
                self.screen.as_mut()?.camera_ended = None;
                WebcamEvent::CameraEnded
            }
        };
        self.show_cameras();
        Some(event)
    }

    /// The webcam that is on films with this camera from now on, whether its
    /// session is there or not (F476).
    async fn film_with(&mut self, camera: OpenCamera) -> Result<(), MediaError> {
        if let Some(screen) = &mut self.screen
            && screen.share.is_filming()
        {
            return screen.share.replace_camera(camera).await;
        }
        let paused = self.paused.as_mut().ok_or(MediaError::Stopped)?;
        paused.replace_camera(camera)
    }

    fn lend_camera(&mut self) -> Option<OpenCamera> {
        let screen = self.screen.as_mut();
        let lent = screen.and_then(|screen| screen.share.lend_camera());
        lent.or_else(|| self.paused.as_mut()?.lend_camera())
    }

    /// The webcam goes off: its camera is released, a share goes on.
    async fn stop_filming(&mut self) {
        self.webcam.end_filming();
        if let Some(paused) = self.paused.take() {
            self.paused = paused.without_webcam();
        }
        if let Some(screen) = &mut self.screen {
            screen.share.stop_webcam().await;
            screen.camera_ended = None;
        }
    }

    /// Publishes the cameras of the moment, to call after each change.
    pub(super) fn show_cameras(&mut self) {
        let screen = self.screen.as_ref();
        let sent = screen.and_then(|screen| screen.share.filmed_frames());
        let paused = || self.paused.as_ref()?.filmed_frames();
        let preview = self.webcam.preview.as_ref();
        let now = CameraImages {
            preview: preview.map(|preview| preview.camera.preview()),
            sent: sent.or_else(paused),
        };
        self.webcam.images.send_if_modified(|shown| {
            let same = |a: &Option<LatestFrame>, b: &Option<LatestFrame>| match (a, b) {
                (Some(a), Some(b)) => a.same_channel(b),
                (None, None) => true,
                (Some(_), None) | (None, Some(_)) => false,
            };
            let changed = !same(&shown.preview, &now.preview) || !same(&shown.sent, &now.sent);
            if changed {
                *shown = now;
            }
            changed
        });
    }
}

impl Engine {
    /// Executes an effect on the cameras.
    pub(super) async fn webcam_command(&mut self, command: WebcamCommand) -> Option<ShareEvent> {
        let webcam = &mut self.share.webcam;
        let event = match command {
            WebcamCommand::List => {
                if let Some(cameras) = self.share.cameras() {
                    self.share.launcher.read_cameras(cameras);
                }
                None
            }
            WebcamCommand::OpenSettings => {
                if let Some(cameras) = self.share.cameras() {
                    drop(tokio::task::spawn_blocking(move || cameras.open_settings()));
                }
                None
            }
            WebcamCommand::Preview(choice) => (!webcam.open_preview(choice)).then(|| {
                let reason = CameraTrouble::Other(WebcamLabel::NoCamera.translated());
                ShareEvent::Webcam(WebcamEvent::PreviewOpened(Err(reason)))
            }),
            WebcamCommand::EndPreview => {
                webcam.end_preview();
                None
            }
            WebcamCommand::Announce => {
                webcam.announced = webcam.preview.take().map(|preview| preview.camera);
                None
            }
            WebcamCommand::Begin(server) => self.begin_webcam(server).await,
            WebcamCommand::Replace => Some(ShareEvent::Webcam(self.replace_camera().await)),
            WebcamCommand::Retune(definition) => {
                if let Some(camera) = self.share.lend_camera() {
                    self.share.webcam.retune(camera, definition);
                }
                None
            }
            WebcamCommand::Stop => {
                self.share.stop_filming().await;
                None
            }
        };
        self.share.show_cameras();
        event
    }

    /// The camera of the preview films in place of the current one.
    async fn replace_camera(&mut self) -> WebcamEvent {
        let camera = self.share.webcam.preview.take();
        let replaced = match camera {
            Some(preview) => self.share.film_with(preview.camera).await,
            None => Err(MediaError::Stopped),
        };
        match replaced {
            Ok(()) => WebcamEvent::Changed,
            Err(error) => WebcamEvent::ChangeRefused(media(&error)),
        }
    }

    /// Links the announced camera to the `screen` session (F476).
    async fn begin_webcam(&mut self, server: ServerId) -> Option<ShareEvent> {
        let failed = |reason| Some(ShareEvent::Webcam(WebcamEvent::BeginFailed(reason)));
        let camera = self.share.webcam.announced.take();
        let codecs = self.share.backend.as_ref().map(|share| &share.codecs);
        let (Some(camera), Some(codecs)) = (camera, codecs.cloned()) else {
            return failed(WebcamLabel::NoCamera.translated());
        };
        let link = self.ensure_screen(server).await;
        // Read after the wait: a viewer may have come between the announcement
        // and now.
        let state = self.manager.state(server).filter(|_| link.is_ok());
        let Some(state) = state else {
            return failed(ShareLabel::VideoLinkFailed.translated());
        };
        let limits = state.video_limits();
        let wanted = state.wanted_versions(VideoKind::Webcam).clone();
        let screen = self.share.screen.as_mut()?;
        let started = screen.share.start_webcam(camera, codecs, limits, wanted);
        match started.await {
            Ok(offer) => {
                screen.camera_ended = screen.share.camera_ended();
                screen.filmed = None;
                self.send_offer(offer).await
            }
            // The session was already lost: the webcam goes on with the next one.
            Err(error) if screen.share.is_filming() => {
                tracing::warn!("webcam not linked to its session: {error}");
                Some(self.lose_screen().await)
            }
            Err(error) => failed(media(&error)),
        }
    }
}
