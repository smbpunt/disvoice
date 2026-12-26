//! Starting model of the engine, drawn from the files read and the
//! launch configuration.

use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use super::audio::AudioDriver;
use super::awake::AwakeDriver;
use super::bridge::VoiceBridge;
use super::desktop::DesktopDriver;
use super::idle::IdleDriver;
use super::inbound;
use super::input::InputDriver;
use super::logs::Exports;
use super::motion::MotionDriver;
use super::prepare::Preparations;
use super::quiet::QuietDriver;
use super::run::Inbox;
use super::share::ShareDriver;
use super::transfers::Transfers;
use super::{Answer, AppConfig, AppHandle, Engine, ShareBackend, files};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::model::AppModel;
use crate::app::themes::{NoTheme, Themes};
use crate::app::view::AppView;
use crate::audio::{Devices, InputListener};
use crate::files::transfer::FileTransport;
use crate::files::transfer::system_downloads;
use crate::identity::{Identity, IdentityError};
use crate::known_servers::KnownServersError;
use crate::media::ShareSupport;
use crate::player::PlayerCommand;
use crate::server_list::ServerList;
use crate::server_list::ServerListError;
use crate::servers::{ServerManager, VoiceIo};

/// Launch on given audio devices, key listener and file transport.
pub(crate) async fn launch_full(
    mut config: AppConfig,
    devices: Arc<Devices>,
    input: Option<Box<dyn InputListener>>,
    transport: Arc<dyn FileTransport>,
) -> Result<AppHandle, LaunchError> {
    let started = start_model(&mut config).await?;
    let system_themes = started.model.system_themes();
    let (publish, views) = watch::channel(Arc::new(started.model.view(&started.manager)));
    let (intents, sent) = mpsc::unbounded_channel();
    let (forwarded, received) = mpsc::unbounded_channel();
    tokio::spawn(inbound::forward(sent, started.manager.cuts(), forwarded));
    let (answers, answered) = mpsc::unbounded_channel();
    let (visits, visit_requests) = mpsc::unbounded_channel();
    let (share, videos) = ShareDriver::new(config.share.take());
    let cameras = share.webcam.images();
    let launcher_preview = share.launcher.preview();
    let own_videos = share.own.videos();
    #[cfg(test)]
    let share_probe = share.inbox.clone();
    #[cfg(test)]
    let sent_probe = started.manager.sent_probe();
    #[cfg(test)]
    let unheard_probe = Arc::clone(&started.model.unheard_alerts);
    let drivers = Drivers {
        devices,
        input,
        transport,
        share,
    };
    let (player, player_commands) = mpsc::unbounded_channel();
    let engine = Engine::new(started, config, drivers, (publish, answers, player));
    let task = tokio::spawn(engine.run(Inbox::new(received, answered, visit_requests)));
    Ok(AppHandle {
        intents,
        views,
        system_themes,
        videos,
        cameras,
        launcher_preview,
        own_videos,
        player: Some(player_commands),
        visits,
        task,
        #[cfg(test)]
        share_probe,
        #[cfg(test)]
        sent_probe,
        #[cfg(test)]
        unheard_probe,
    })
}

/// What the files and the system give before the first screen.
struct Started {
    model: AppModel,
    manager: ServerManager,
    identity: Arc<Identity>,
    voice: VoiceIo,
    desktop: DesktopDriver,
    quiet: QuietDriver,
    awake: AwakeDriver,
    motion: MotionDriver,
}

/// Reads the files, connects nothing yet, and learns what the system
/// offers: whether the window shows at launch is known before the first
/// screen.
async fn start_model(config: &mut AppConfig) -> Result<Started, LaunchError> {
    let dir = config.data_dir.clone();
    let loaded = tokio::task::spawn_blocking(move || files::load_files(&dir))
        .await
        .map_err(|_| LaunchError::Interrupted)??;
    let identity = Arc::new(loaded.identity);
    let (mut manager, voice) =
        ServerManager::new(Arc::clone(&identity), loaded.known, config.manager.clone());
    manager.keep_passwords(loaded.passwords);
    let mut model = initial_model(config, loaded.saved, loaded.interface, loaded.themes).await?;
    model.set_library(loaded.library);
    model.set_notifications(loaded.notifications);
    model.server_photos = loaded.server_photos;
    let key = identity.public_key().to_string();
    model.loaded(loaded.prefs, loaded.prefs_error, key);
    let backend = config.desktop.take();
    let quiet = QuietDriver::new(backend.as_ref().map(|backend| Arc::clone(&backend.quiet)));
    model.set_quiet_available(quiet.available());
    let awake = AwakeDriver::new(backend.as_ref().map(|backend| Arc::clone(&backend.awake)));
    let motion = MotionDriver::new(backend.as_ref().map(|backend| Arc::clone(&backend.motion)));
    model.desktop.motion = motion.first().await;
    let (desktop, offered) = DesktopDriver::new(backend);
    model.set_desktop(offered.tray, offered.autostart, offered.launch);
    Ok(Started {
        model,
        manager,
        identity,
        voice,
        desktop,
        quiet,
        awake,
        motion,
    })
}

/// The devices and the system services given to the engine.
struct Drivers {
    devices: Arc<Devices>,
    input: Option<Box<dyn InputListener>>,
    transport: Arc<dyn FileTransport>,
    share: ShareDriver,
}

/// Where the engine sends the screens, the answers to its requests and what
/// the player of the videos must do.
type Outlets = (
    watch::Sender<Arc<AppView>>,
    mpsc::UnboundedSender<Answer>,
    mpsc::UnboundedSender<PlayerCommand>,
);

impl Engine {
    fn new(
        started: Started,
        config: AppConfig,
        drivers: Drivers,
        (publish, answers, player): Outlets,
    ) -> Self {
        let Started {
            mut model,
            manager,
            identity,
            voice,
            desktop,
            quiet,
            awake,
            motion,
        } = started;
        let input = InputDriver::new(drivers.input, manager.cuts());
        let idle = IdleDriver::new(config.idle, config.idle_period);
        model.set_idle_supported(idle.supported());
        Self {
            model,
            manager,
            identity,
            options: config.manager,
            audio: AudioDriver::new(drivers.devices, input.keys()),
            input,
            idle,
            bridge: VoiceBridge::new(voice),
            data_dir: config.data_dir,
            publish,
            answers,
            log_tail: None,
            exports: Exports::new(),
            preparations: Preparations::new(),
            transfers: Transfers::new(drivers.transport),
            share: drivers.share,
            asks: super::asks::Asks::new(),
            desktop,
            quiet,
            awake,
            motion,
            player,
        }
    }
}

/// Starting model: saved servers, screen share, interface and
/// about.
pub(super) async fn initial_model(
    config: &AppConfig,
    saved: ServerList,
    interface: InterfacePrefs,
    themes: Themes,
) -> Result<AppModel, LaunchError> {
    let mut model = AppModel::new(saved, config.zone, themes);
    if let Some(backend) = config.share.clone() {
        model.set_cameras_here(backend.cameras.is_some());
        model.set_share_support(share_support(backend).await?, true);
    }
    model.set_interface(interface, &config.locale, config.appearance);
    model.set_about(config.about.clone(), config.data_dir.clone());
    model.set_player_support(config.player.clone());
    model.files.system_downloads = system_downloads();
    Ok(model)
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
    /// No theme to draw with (F493).
    #[error(transparent)]
    NoTheme(#[from] NoTheme),
    /// The reading of the files was interrupted.
    #[error("lecture des fichiers du client interrompue")]
    Interrupted,
}

/// F129: sharing depends on the system, read outside the Tokio tasks. Watching
/// depends on a decoder, checked afterwards without delaying the window.
async fn share_support(backend: ShareBackend) -> Result<ShareSupport, LaunchError> {
    tokio::task::spawn_blocking(move || backend.picker.support())
        .await
        .map_err(|_| LaunchError::Interrupted)
}
