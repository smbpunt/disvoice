//! Complete engine (model + manager + audio chain on test devices)
//! against a real server, on free ports. No real microphone
//! is opened.

mod admin;
mod admin_channel;
mod admin_mute;
mod alert_moderation;
mod alerts;
mod attach;
mod awake;
mod call;
mod closed_mic;
mod closed_mic_busy;
mod cue_deafened;
mod cue_listen;
mod desktop;
mod desktop_icon;
mod duck;
mod fetches;
mod fingerprints;
mod formatting;
mod gifs;
mod home;
mod interface;
mod library;
mod logs;
mod member_card;
mod member_count;
mod members;
mod mentions;
mod moderation;
mod music;
mod my_rights;
mod nickname;
#[cfg(feature = "deepfilter")]
mod noise;
mod notifications;
mod photo_fetches;
mod photo_sessions;
mod photos;
mod pictures;
mod presence;
mod presence_auth;
mod preview_fetches;
mod priority;
mod profile;
mod push_to_talk;
mod queue_restart;
mod raw_admin;
mod scope_settings;
mod self_voice;
mod server_photo;
mod server_theme;
mod share;
mod share_departures;
mod share_faults;
mod share_live;
mod share_plan;
mod share_videos;
mod shortcuts;
mod storage;
mod storage_settings;
mod themes;
mod transfer_driver;
mod transfer_stops;
mod transfers;
mod unheard;
mod video_admin;
mod voice;
mod webcam;

use std::path::Path;
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::open_server::start;
use disvoice_server::{Config, RunningServer, ServerOptions};
use tempfile::TempDir;
use tokio::sync::watch;

use super::{AppConfig, AppHandle, DesktopBackend, ShareBackend, launch_full};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{CardAnchor, DesktopIntent, Field, Intent, MemberCardIntent};
use crate::app::time::TimeZoneChoice;
use crate::app::view::{AppView, ChannelItem, MainView, ModalView, ServerView};
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::{Devices, InputListener, NoiseReduction};
use crate::files::transfer::FileTransport;
use crate::presence::{FakeIdle, IdleSource};
use crate::servers::{ManagerOptions, ReconnectPolicy};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(30);

/// The engine tests read the idle time often, so as not to wait 5 seconds
/// per step.
const IDLE_PERIOD: Duration = Duration::from_millis(20);

/// Server with a text channel and a "salon" voice channel.
async fn server(data: &Path) -> RunningServer {
    server_on(data, 0).await
}

/// Same server, on a given WebSocket port (0: free port).
async fn server_on(data: &Path, port: u16) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Chez nous\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n"
    ))
    .expect("configuration de test valide");
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .expect("server start")
}

/// Complete client: application engine on test audio
/// devices, its own data folder.
struct Client {
    app: AppHandle,
    views: watch::Receiver<Arc<AppView>>,
    streams: std_mpsc::Receiver<FakeStream>,
    /// Held by the test: the openings of a microphone wait for it.
    inputs_held: Arc<Mutex<()>>,
    /// Data folder of the client.
    dir: TempDir,
}

impl Client {
    /// Launches a client; noise reduction is off (it would smother
    /// the test sine).
    async fn launch() -> Self {
        Self::launch_with(AudioPrefs::default(), None).await
    }

    /// Launches a client with these settings (noise reduction off) and
    /// this push-to-talk key listener.
    async fn launch_with(prefs: AudioPrefs, input: Option<Box<dyn InputListener>>) -> Self {
        Self::launch_full(prefs, input, None).await
    }

    /// Launches a client with this screen share system.
    async fn launch_sharing(share: ShareBackend) -> Self {
        Self::launch_full(AudioPrefs::default(), None, Some(share)).await
    }

    async fn launch_full(
        prefs: AudioPrefs,
        input: Option<Box<dyn InputListener>>,
        share: Option<ShareBackend>,
    ) -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        Self::launch_in(dir, prefs, input, share).await
    }

    /// Launches a client on this data folder, already filled by the test.
    async fn launch_in(
        dir: TempDir,
        prefs: AudioPrefs,
        input: Option<Box<dyn InputListener>>,
        share: Option<ShareBackend>,
    ) -> Self {
        let transport = Arc::new(crate::files::transfer::HttpTransport::default());
        let idle = Box::new(FakeIdle::unsupported());
        Self::start(dir, prefs, (input, share), transport, (idle, None)).await
    }

    /// Launches a client whose file transfers go through `transport`.
    async fn launch_transport(transport: Arc<dyn FileTransport>) -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let idle = Box::new(FakeIdle::unsupported());
        Self::start(
            dir,
            AudioPrefs::default(),
            (None, None),
            transport,
            (idle, None),
        )
        .await
    }

    /// Launches a client whose system idle time is read on `idle`
    /// (F288, F289).
    async fn launch_idle(idle: impl IdleSource + 'static) -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let transport = Arc::new(crate::files::transfer::HttpTransport::default());
        let idle = Box::new(idle);
        Self::start(
            dir,
            AudioPrefs::default(),
            (None, None),
            transport,
            (idle, None),
        )
        .await
    }

    async fn start(
        dir: TempDir,
        mut prefs: AudioPrefs,
        (input, share): (Option<Box<dyn InputListener>>, Option<ShareBackend>),
        transport: Arc<dyn FileTransport>,
        (idle, desktop): (Box<dyn IdleSource>, Option<DesktopBackend>),
    ) -> Self {
        let with_desktop = desktop.is_some();
        prefs.audio.noise_reduction = NoiseReduction::Off;
        prefs.save(dir.path()).expect("test settings");
        let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
        let inputs_held = fake.inputs_held();
        let devices = Arc::new(Devices {
            inputs: Box::new(fake.clone()),
            outputs: Box::new(fake),
        });
        let config = AppConfig {
            data_dir: dir.path().to_path_buf(),
            zone: TimeZoneChoice::Fixed(0),
            manager: ManagerOptions {
                reconnect: ReconnectPolicy {
                    initial: Duration::from_millis(100),
                    max: Duration::from_millis(500),
                },
                ..ManagerOptions::default()
            },
            share,
            about: crate::app::about::AboutInfo::default(),
            locale: "fr-FR".into(),
            appearance: crate::app::interface_prefs::Appearance::Dark,
            idle,
            idle_period: IDLE_PERIOD,
            desktop,
            player: Ok(()),
        };
        let app = launch_full(config, devices, input, transport)
            .await
            .expect("application launch");
        // The window in the foreground, as the interface says at opening;
        // with a desktop, the test says it as the interface would.
        if !with_desktop {
            app.send(Intent::Desktop(DesktopIntent::Foreground(true)));
        }
        let views = app.views();
        Self {
            app,
            views,
            streams,
            inputs_held,
            dir,
        }
    }

    fn send(&self, intent: Intent) {
        assert!(self.app.send(intent), "engine stopped");
    }

    /// Adds the server through the form, like the user.
    async fn add_server(&mut self, server: &RunningServer, nickname: &str) {
        self.add_server_at(server.local_addr().port(), nickname)
            .await;
    }

    /// Adds the server listening on `port` of this machine.
    async fn add_server_at(&mut self, port: u16, nickname: &str) {
        let listed = self.views.borrow().servers.len();
        self.send(Intent::OpenAddServer);
        self.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
        self.send(Intent::Edit(Field::Port, port.to_string()));
        self.send(Intent::Edit(Field::Nickname, nickname.into()));
        self.send(Intent::ConfirmAddServer);
        // The new server listed: the screen before the form was handled
        // may show another server already connected.
        self.wait("server added", |view| {
            view.servers.len() > listed
                && view.modal.is_none()
                && shown(view).is_some_and(|server| server.banner.is_none())
        })
        .await;
    }

    /// Waits for a screen satisfying `done`.
    async fn wait(&mut self, what: &str, done: impl Fn(&AppView) -> bool) -> Arc<AppView> {
        let views = &mut self.views;
        let waiting = async {
            loop {
                let view = views.borrow_and_update().clone();
                if done(&view) {
                    return view;
                }
                views.changed().await.expect("moteur actif");
            }
        };
        match tokio::time::timeout(WAIT, waiting).await {
            Ok(view) => view,
            Err(_) => panic!("expected: {what}; last screen: {:#?}", self.views.borrow()),
        }
    }

    /// Next stream opened by the audio chain.
    async fn stream(&self) -> FakeStream {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            match self.streams.try_recv() {
                Ok(stream) => return stream,
                Err(std_mpsc::TryRecvError::Empty) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(error) => panic!("flux audio attendu : {error}"),
            }
        }
    }

    async fn shutdown(self) {
        self.app.shutdown().await;
    }
}

/// Server displayed.
fn shown(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => None,
    }
}

/// Channel of the displayed server.
fn channel<'a>(view: &'a AppView, name: &str) -> Option<&'a ChannelItem> {
    shown(view)?
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.name == name)
}

/// Click on a member of the server `client` displays, in the middle of
/// a large window (F306).
fn open_card(client: &Client, user: disvoice_protocol::UserId) -> Intent {
    let server = shown(&client.views.borrow()).expect("displayed server").id;
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    let target = crate::app::intent::CardTarget::new(server, user);
    Intent::MemberCard(MemberCardIntent::Open(target, anchor))
}

/// The open card offers the voice actions (F310).
fn card_voice(view: &AppView) -> bool {
    matches!(&view.modal, Some(ModalView::MemberCard(card)) if card.voice.is_some())
}
