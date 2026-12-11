//! Application engine: a Tokio task that holds the model, the
//! server manager, the audio chain and the listening of the
//! push-to-talk key, receives the interface actions, reads the server
//! and audio chain events, executes the effects and publishes the up-to-date
//! screen.
//!
//! The interface exchanges with it only by messages: it sends
//! [`Intent`]s without ever waiting, and reads the last published [`AppView`].

mod audio;
mod bridge;
mod execute;
mod files;
mod input;
mod logs;
mod prepare;
mod share;
mod share_exec;
mod start;
#[cfg(test)]
mod tests;
mod visit;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::about::AboutInfo;
use super::command::Purpose;
use super::intent::Intent;
use super::interface_prefs::Appearance;
use super::model::AppModel;
use super::time::TimeZoneChoice;
use super::view::AppView;
use crate::audio::{Devices, InputListener, system_devices};
use crate::identity::{Identity, IdentityError};
use crate::known_servers::KnownServersError;
use crate::logs::LogTail;
use crate::server_list::ServerListError;
use crate::servers::{ManagerOptions, RequestError, ServerId, ServerManager};
use audio::{AudioDriver, AudioEvent, AudioReport};
use bridge::VoiceBridge;
use input::InputDriver;
use logs::Exports;
use prepare::Preparations;
use share::ShareDriver;
pub use share::{ShareBackend, VideoFeed};
pub use visit::Closing;
use visit::now;

/// Refresh of the displayed microphone level (F20).
const LEVEL_REFRESH: Duration = Duration::from_millis(50);

/// Re-reading of the log file, log view open (F64).
const LOG_REFRESH: Duration = Duration::from_millis(300);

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
}

/// Launch failure.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    /// Unreadable local identity.
    #[error(transparent)]
    Identity(#[from] IdentityError),
    /// Unreadable known servers file.
    #[error(transparent)]
    KnownServers(#[from] KnownServersError),
    /// Unreadable server list.
    #[error(transparent)]
    ServerList(#[from] ServerListError),
    /// The reading of the files was interrupted.
    #[error("lecture des fichiers du client interrompue")]
    Interrupted,
}

/// Interface access to the engine.
pub struct AppHandle {
    intents: mpsc::UnboundedSender<Intent>,
    views: watch::Receiver<Arc<AppView>>,
    video: VideoFeed,
    /// Requests to save the last visit, at closing (F167).
    visits: mpsc::UnboundedSender<oneshot::Sender<()>>,
    task: JoinHandle<()>,
    /// Mailbox of the share chain, to provoke in tests what
    /// the network or the system would do.
    #[cfg(test)]
    share_probe: mpsc::UnboundedSender<share::Wake>,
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

    /// Image of the watched share (F120), apart from the screens: only the
    /// video view redraws at each image.
    pub fn video(&self) -> VideoFeed {
        self.video.clone()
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
    let dir = config.data_dir.clone();
    let loaded = tokio::task::spawn_blocking(move || files::load_files(&dir))
        .await
        .map_err(|_| LaunchError::Interrupted)??;
    let identity = Arc::new(loaded.identity);
    let (mut manager, voice) =
        ServerManager::new(Arc::clone(&identity), loaded.known, config.manager.clone());
    manager.keep_passwords(loaded.passwords);
    let mut model = start::initial_model(&config, loaded.saved, loaded.interface).await?;
    model.set_library(loaded.library);
    let key = identity.public_key().to_string();
    model.loaded(loaded.prefs, loaded.prefs_error, key);
    let (publish, views) = watch::channel(Arc::new(model.view(&manager)));
    let (intents, received) = mpsc::unbounded_channel();
    let (answers, answered) = mpsc::unbounded_channel();
    let (visits, visit_requests) = mpsc::unbounded_channel();
    let input = InputDriver::new(input);
    let (share, video) = ShareDriver::new(config.share);
    #[cfg(test)]
    let share_probe = share.inbox.clone();
    let engine = Engine {
        model,
        manager,
        identity,
        options: config.manager,
        audio: AudioDriver::new(devices, input.key()),
        input,
        bridge: VoiceBridge::new(voice),
        data_dir: config.data_dir,
        publish,
        answers,
        log_tail: None,
        exports: Exports::new(),
        preparations: Preparations::new(),
        share,
    };
    let task = tokio::spawn(engine.run(received, answered, visit_requests));
    Ok(AppHandle {
        intents,
        views,
        video,
        visits,
        task,
        #[cfg(test)]
        share_probe,
    })
}

/// Timer that skips the missed ticks.
fn ticker(period: Duration) -> tokio::time::Interval {
    let mut ticker = tokio::time::interval(period);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker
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
    /// Screen share (F117–F125).
    share: ShareDriver,
}

impl Engine {
    async fn run(
        mut self,
        mut intents: mpsc::UnboundedReceiver<Intent>,
        mut answered: mpsc::UnboundedReceiver<Answer>,
        mut visits: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    ) {
        let mut start = self.model.visit_started(now());
        start.extend(self.model.start());
        self.execute(start).await;
        self.publish_view();
        let (mut level, mut logs) = (ticker(LEVEL_REFRESH), ticker(LOG_REFRESH));
        loop {
            let commands = tokio::select! {
                intent = intents.recv() => match intent {
                    Some(intent) => self.model.handle_intent(intent, &self.manager),
                    None => break,
                },
                Some(event) = self.manager.next_event() => {
                    let mut commands = self.model.handle_event(&event, &self.manager);
                    commands.extend(self.share_message(&event).await);
                    commands
                }
                Some(done) = visits.recv() => self.record_visit(done).await,
                Some((server, purpose, result)) = answered.recv() => {
                    self.model.request_answered(server, purpose, result, &self.manager)
                }
                Some(action) = self.input.next_hit() => {
                    self.model.shortcut_pressed(action, &self.manager)
                }
                Some(result) = self.exports.next() => {
                    self.model.logs_exported(result);
                    Vec::new()
                }
                Some(done) = self.preparations.next() => {
                    self.model.file_prepared(done, &self.manager);
                    Vec::new()
                }
                wake = self.share.next_wake() => self.share_wake(wake).await,
                event = self.audio.next_event() => self.audio_event(event),
                _ = level.tick(), if self.model.wants_level() => {
                    if let Some(current) = self.audio.level() {
                        self.model.set_level(current);
                    }
                    Vec::new()
                }
                _ = logs.tick(), if self.model.wants_logs() => {
                    self.read_logs().await;
                    Vec::new()
                }
            };
            self.settle(commands).await;
        }
        self.stop().await;
    }

    /// After each wake-up: effects executed, audio chain set,
    /// logs forgotten if no longer displayed, screen published.
    async fn settle(&mut self, commands: Vec<super::command::Command>) {
        self.execute(commands).await;
        self.drive_audio().await;
        self.forget_logs();
        self.publish_view();
    }

    /// Closes the share, the audio chain and the connections.
    async fn stop(mut self) {
        self.share.discard();
        self.share.close_screen().await;
        self.audio.stop(&mut self.bridge).await;
        self.manager.shutdown().await;
    }

    /// Change published by the audio chain: speech (F25), microphone test
    /// (F127), noise reduction (F126).
    fn audio_event(&mut self, event: AudioEvent) -> Vec<super::command::Command> {
        match event {
            AudioEvent::Speaking(speaking) => self.model.speaking_changed(speaking, &self.manager),
            AudioEvent::MicTest(phase) => {
                self.model.mic_test_changed(phase);
                Vec::new()
            }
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
            Some(AudioReport::Stopped) => self.model.audio_stopped(),
            Some(AudioReport::Failed(error)) => {
                tracing::warn!("audio chain: {error}");
                self.model.audio_failed(&error);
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

    /// Publishes the screen; the text of the new or edited messages of the
    /// displayed channel is parsed just before, once (F190, F200).
    fn publish_view(&mut self) {
        self.model.sync_bodies(&self.manager);
        let view = self.model.view(&self.manager);
        self.publish.send_if_modified(|current| {
            let changed = **current != view;
            if changed {
                *current = Arc::new(view);
            }
            changed
        });
    }
}
