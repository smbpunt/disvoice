//! Application engine: a Tokio task that holds the model, the
//! server manager, the audio chain and the listening of the
//! push-to-talk key, receives the interface actions, reads the server
//! and audio chain events, executes the effects and publishes the up-to-date
//! screen.
//!
//! The interface exchanges with it only by messages: it sends
//! [`Intent`]s without ever waiting, and reads the last published [`AppView`].

mod asks;
mod audio;
mod awake;
mod bridge;
mod desktop;
mod execute;
mod files;
mod idle;
mod inbound;
mod input;
mod launcher;
mod logs;
#[cfg(feature = "measure")]
pub(crate) mod measure;
mod motion;
mod own_images;
mod prepare;
mod quiet;
mod run;
mod saves;
mod share;
mod share_exec;
mod share_videos;
mod start;
#[cfg(test)]
mod tests;
mod themes;
mod transfer_orders;
mod transfer_start;
mod transfer_tasks;
mod transfers;
mod visit;
mod webcam;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use disvoice_theme::Theme;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::about::AboutInfo;
use super::command::Purpose;
use super::intent::Intent;
use super::interface_prefs::Appearance;
use super::model::AppModel;
use super::time::TimeZoneChoice;
use super::view::AppView;
use crate::audio::{Devices, InputListener, PriorityVoice, system_devices};
use crate::files::transfer::HttpTransport;
use crate::identity::Identity;
use crate::logs::LogTail;
use crate::player::{PlayerCommand, PlayerError};
use crate::presence::IdleSource;
use crate::servers::{ManagerOptions, RequestError, ServerId, ServerManager};
use audio::{AudioDriver, AudioEvent, AudioReport};
use awake::AwakeDriver;
use bridge::VoiceBridge;
pub use desktop::DesktopBackend;
use desktop::DesktopDriver;
pub use idle::IDLE_PERIOD;
use idle::IdleDriver;
use input::InputDriver;
use logs::Exports;
use motion::MotionDriver;
use prepare::Preparations;
use quiet::QuietDriver;
use run::ticker;
pub use share::ShareBackend;
use share::ShareDriver;
pub use share_videos::{VideoFeed, WatchedVideo, WatchedVideos};
pub use start::LaunchError;
pub(crate) use start::launch_full;
use transfers::Transfers;
pub use visit::Closing;
pub use webcam::CameraImages;

/// Launch settings.
pub struct AppConfig {
    /// Client folder: identity, known servers, server list.
    pub data_dir: PathBuf,
    /// Time zone for displaying dates.
    pub zone: TimeZoneChoice,
    /// Server manager settings.
    pub manager: ManagerOptions,
    /// System screen share (F117, F129); `None`: neither sharing nor
    /// watching.
    pub share: Option<ShareBackend>,
    /// Client build and system, for "About" and the log export
    /// (F147, F148).
    pub about: AboutInfo,
    /// System language, as the system returns it (`fr-FR`,
    /// `en_US.UTF-8`...), read before the window (F186); empty: English.
    pub locale: String,
    /// Light or dark system appearance, read before the window
    /// (F162): the first view already has the right theme, without a flash.
    pub appearance: Appearance,
    /// System idle time and screen state, for the automatic "Away"
    /// (F288, F289), read by the engine outside the interface.
    pub idle: Box<dyn IdleSource>,
    /// Time between two readings of `idle`: [`IDLE_PERIOD`] in the client.
    pub idle_period: Duration,
    /// Icon near the clock, badge and launch at session start (F350 to
    /// F356); `None`: none of them, and the close button quits.
    pub desktop: Option<DesktopBackend>,
    /// Can the player of the videos be opened here (F538)? The answer of
    /// [`PlayerHost::support`].
    ///
    /// [`PlayerHost::support`]: crate::player::PlayerHost::support
    pub player: Result<(), PlayerError>,
}

/// Interface access to the engine.
pub struct AppHandle {
    intents: mpsc::UnboundedSender<Intent>,
    views: watch::Receiver<Arc<AppView>>,
    system_themes: [Arc<Theme>; 2],
    videos: WatchedVideos,
    cameras: watch::Receiver<CameraImages>,
    launcher_preview: WatchedVideos,
    own_videos: WatchedVideos,
    player: Option<mpsc::UnboundedReceiver<PlayerCommand>>,
    /// Requests to save the last visit, at closing (F167).
    visits: mpsc::UnboundedSender<oneshot::Sender<()>>,
    task: JoinHandle<()>,
    /// Mailbox of the share chain, to provoke in tests what
    /// the network or the system would do.
    #[cfg(test)]
    share_probe: mpsc::UnboundedSender<share::Wake>,
    /// What the client really sends to its servers.
    #[cfg(test)]
    sent_probe: crate::servers::SentProbe,
    /// Alerts "nobody hears you" that reached the model.
    #[cfg(test)]
    unheard_probe: Arc<std::sync::atomic::AtomicU64>,
}

impl AppHandle {
    /// Passes on a user action; never blocks. `false` if
    /// the engine is stopped.
    pub fn send(&self, intent: Intent) -> bool {
        self.intents.send(intent).is_ok()
    }

    /// Sender of the actions, cloneable, for the interface's
    /// event handlers.
    pub fn sender(&self) -> mpsc::UnboundedSender<Intent> {
        self.intents.clone()
    }

    /// Published screens: the latest is always available.
    pub fn views(&self) -> watch::Receiver<Arc<AppView>> {
        self.views.clone()
    }

    /// The two themes "System" goes between (F162), light then dark: the
    /// interface may prepare their backdrops. The one to apply is
    /// [`AppView::theme`].
    pub fn system_themes(&self) -> &[Arc<Theme>; 2] {
        &self.system_themes
    }

    /// All the watched videos (F461), shares and webcams, each with its own
    /// images ([`VideoFeed`]), apart from the screens: only the video views
    /// redraw at each image.
    pub fn videos(&self) -> WatchedVideos {
        self.videos.clone()
    }

    /// Images of one's own cameras: that of the launcher and that of the
    /// webcam, not mirrored.
    pub fn cameras(&self) -> watch::Receiver<CameraImages> {
        self.cameras.clone()
    }

    /// Preview of the launcher (F450): a video while it shows one, that of my
    /// share or of my webcam, my camera already in a mirror (F480). Seen by me
    /// alone.
    pub fn launcher_preview(&self) -> WatchedVideos {
        self.launcher_preview.clone()
    }

    /// My own share and my webcam, in a mirror, while the call view shows them
    /// (F459, F480): images taken here, not received back.
    pub fn own_videos(&self) -> WatchedVideos {
        self.own_videos.clone()
    }

    /// What the model asks of the player of the videos (F530), for the
    /// [`PlayerSeat`] of the interface: once, `None` afterwards.
    ///
    /// [`PlayerSeat`]: crate::player::PlayerSeat
    pub fn take_player_commands(&mut self) -> Option<mpsc::UnboundedReceiver<PlayerCommand>> {
        self.player.take()
    }

    /// Saving of the last visit, to request when the client
    /// closes (F167).
    pub fn closing(&self) -> Closing {
        Closing::new(self.visits.clone())
    }

    /// Provokes the loss of the `screen` session under the chain (tests).
    #[cfg(test)]
    pub(crate) fn lose_screen_session(&self) {
        let _ = self.share_probe.send(share::Wake::LoseSession);
    }

    /// What the client really sends to its servers (tests).
    #[cfg(test)]
    pub(crate) fn sent(&self) -> &crate::servers::SentProbe {
        &self.sent_probe
    }

    /// Alerts "nobody hears you" that reached the model (tests).
    #[cfg(test)]
    pub(crate) fn unheard_alerts(&self) -> u64 {
        self.unheard_probe.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Stops the engine and closes the connections.
    pub async fn shutdown(self) {
        drop(self.intents);
        if let Err(error) = self.task.await {
            tracing::warn!("application engine stop: {error}");
        }
    }
}

/// Loads the client files, starts the engine and the connection to the
/// saved servers, without listening to the push-to-talk key (reported
/// unavailable, F103). To call inside a Tokio runtime.
pub async fn launch(config: AppConfig) -> Result<AppHandle, LaunchError> {
    launch_with(config, Arc::new(system_devices()), None).await
}

/// Like [`launch`], with the listening of the system's push-to-talk key
/// (F101).
pub async fn launch_with_input(
    config: AppConfig,
    input: Box<dyn InputListener>,
) -> Result<AppHandle, LaunchError> {
    launch_with(config, Arc::new(system_devices()), Some(input)).await
}

/// Launch on given audio devices and a given key listener.
pub(crate) async fn launch_with(
    config: AppConfig,
    devices: Arc<Devices>,
    input: Option<Box<dyn InputListener>>,
) -> Result<AppHandle, LaunchError> {
    launch_full(config, devices, input, Arc::new(HttpTransport::default())).await
}

/// Response to a request returned to the engine: a refusal, or an `ack` awaited
/// by the model ([`Purpose::wants_ack`]).
type Answer = (ServerId, Purpose, Result<(), RequestError>);

/// Model, manager, audio chain and channels of the engine task.
struct Engine {
    model: AppModel,
    manager: ServerManager,
    identity: Arc<Identity>,
    options: ManagerOptions,
    audio: AudioDriver,
    /// Listening to the push-to-talk key and the shortcuts (F101, F145).
    input: InputDriver,
    /// Reading of the system idle time (F288, F289).
    idle: IdleDriver,
    bridge: VoiceBridge,
    data_dir: PathBuf,
    publish: watch::Sender<Arc<AppView>>,
    answers: mpsc::UnboundedSender<Answer>,
    /// Reading of the log file, its view displayed (F64, F149).
    log_tail: Option<LogTail>,
    /// Log exports being written (F148).
    exports: Exports,
    /// Attached files being prepared (F239).
    preparations: Preparations,
    /// Files being sent or downloaded (F237, F243).
    transfers: Transfers,
    /// Screen share (F117–F125).
    share: ShareDriver,
    /// Requests answered to their sender alone (storage, F255).
    asks: asks::Asks,
    /// Icon, badge and launch at session start (F350 to F356).
    desktop: DesktopDriver,
    /// Reading of the system's "Do not disturb" mode (F344).
    quiet: QuietDriver,
    /// The screen kept on while a watched share is in sight (F489).
    awake: AwakeDriver,
    /// Reading of the system's request for fewer animations (F497).
    motion: MotionDriver,
    /// The player of the videos, in the interface (F530).
    player: mpsc::UnboundedSender<PlayerCommand>,
}

impl Engine {
    /// Change published by the audio chain: speech (F25), priority
    /// speaker key (F430), microphone test (F127), noise reduction (F126).
    fn audio_event(&mut self, event: AudioEvent) -> Vec<super::command::Command> {
        match event {
            AudioEvent::Speaking(speaking) => self.model.speaking_changed(speaking, &self.manager),
            AudioEvent::Priority(voice) => self.model.priority_voice_changed(voice, &self.manager),
            AudioEvent::MicTest(phase) => {
                self.model.mic_test_changed(phase);
                Vec::new()
            }
            AudioEvent::Unheard => self.model.unheard(&self.manager),
            AudioEvent::Noise(status) => {
                self.model.noise_status_changed(status);
                Vec::new()
            }
        }
    }

    /// Starts, stops or sets the audio chain according to the model; the
    /// push-to-talk key and the shortcuts are listened to while the chain
    /// runs, and on the "Shortcuts" tab.
    async fn drive_audio(&mut self) {
        let plan = self.model.audio_plan(&self.manager);
        let wanted = self.model.inputs_wanted(plan.is_some());
        if let Some(refusals) = self.input.reconcile(wanted.as_ref())
            && let Some(wanted) = &wanted
        {
            self.model.inputs_watched(&wanted.list, &refusals);
        }
        let report = self.audio.reconcile(plan, &mut self.bridge).await;
        match report {
            None => {}
            Some(AudioReport::Stopped) => {
                self.model.audio_stopped();
                self.end_priority().await;
            }
            Some(AudioReport::Failed(error)) => {
                tracing::warn!("audio chain: {error}");
                self.model.audio_failed(&error);
                self.end_priority().await;
            }
            Some(AudioReport::DeviceRefused {
                input,
                output,
                error,
            }) => {
                tracing::warn!("audio device: {error}");
                let commands = self.model.device_refused(input, output, &error);
                self.execute(commands).await;
            }
        }
    }

    /// No microphone any more: my priority, if still in voice, must not leave
    /// the others lowered.
    async fn end_priority(&mut self) {
        let commands = self
            .model
            .priority_voice_changed(PriorityVoice::Off, &self.manager);
        self.execute(commands).await;
    }

    /// Publishes the screen; the text of the new or edited messages of the
    /// displayed channel is parsed just before, once (F190, F200).
    fn publish_view(&mut self) {
        self.model.sync_bodies(&self.manager);
        let view = self.model.next_view(&self.manager);
        self.publish.send_if_modified(|current| {
            let changed = **current != view;
            if changed {
                *current = Arc::new(view);
            }
            changed
        });
    }
}
