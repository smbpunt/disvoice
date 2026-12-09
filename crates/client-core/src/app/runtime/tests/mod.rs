//! Moteur complet (modèle + gestionnaire + chaîne audio sur périphériques
//! de test) contre un vrai serveur, sur des ports libres. Aucun vrai micro
//! n'est ouvert.

mod admin;
mod admin_mute;
mod alert_moderation;
mod alerts;
mod call;
mod formatting;
mod home;
mod interface;
mod library;
mod logs;
mod mentions;
mod moderation;
#[cfg(feature = "deepfilter")]
mod noise;
mod push_to_talk;
mod self_voice;
mod share;
mod share_faults;
mod shortcuts;
mod voice;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::watch;

use super::{AppConfig, AppHandle, ShareBackend, launch_with};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Field, Intent};
use crate::app::time::TimeZoneChoice;
use crate::app::view::{AppView, ChannelItem, MainView, ServerView};
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::{Devices, InputListener, NoiseReduction};
use crate::servers::{ManagerOptions, ReconnectPolicy};

const WAIT: Duration = Duration::from_secs(30);

/// Serveur avec un canal texte et un canal vocal « salon ».
async fn server(data: &Path) -> RunningServer {
    server_on(data, 0).await
}

/// Même serveur, sur un port WebSocket donné (0 : port libre).
async fn server_on(data: &Path, port: u16) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Chez nous\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n"
    ))
    .expect("configuration de test valide");
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .expect("démarrage du serveur")
}

/// Client complet : moteur de l'application sur des périphériques audio de
/// test, dossier de données à lui.
struct Client {
    app: AppHandle,
    views: watch::Receiver<Arc<AppView>>,
    streams: std_mpsc::Receiver<FakeStream>,
    /// Dossier de données du client.
    dir: TempDir,
}

impl Client {
    /// Lance un client ; la réduction de bruit est coupée (elle étoufferait
    /// le sinus de test).
    async fn launch() -> Self {
        Self::launch_with(AudioPrefs::default(), None).await
    }

    /// Lance un client avec ces réglages (réduction de bruit coupée) et
    /// cette écoute de la touche de push-to-talk.
    async fn launch_with(prefs: AudioPrefs, input: Option<Box<dyn InputListener>>) -> Self {
        Self::launch_full(prefs, input, None).await
    }

    /// Lance un client avec ce système de partage d'écran.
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

    /// Lance un client sur ce dossier de données, déjà rempli par le test.
    async fn launch_in(
        dir: TempDir,
        mut prefs: AudioPrefs,
        input: Option<Box<dyn InputListener>>,
        share: Option<ShareBackend>,
    ) -> Self {
        prefs.audio.noise_reduction = NoiseReduction::Off;
        prefs.save(dir.path()).expect("réglages de test");
        let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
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
        };
        let app = launch_with(config, devices, input)
            .await
            .expect("lancement de l'application");
        let views = app.views();
        Self {
            app,
            views,
            streams,
            dir,
        }
    }

    fn send(&self, intent: Intent) {
        assert!(self.app.send(intent), "moteur arrêté");
    }

    /// Ajoute le serveur par le formulaire, comme l'utilisateur.
    async fn add_server(&mut self, server: &RunningServer, nickname: &str) {
        let port = server.local_addr().port();
        self.send(Intent::OpenAddServer);
        self.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
        self.send(Intent::Edit(Field::Port, port.to_string()));
        self.send(Intent::Edit(Field::Nickname, nickname.into()));
        self.send(Intent::ConfirmAddServer);
        self.wait("serveur ajouté", |view| {
            view.modal.is_none() && shown(view).is_some_and(|server| server.banner.is_none())
        })
        .await;
    }

    /// Attend un écran vérifiant `done`.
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
            Err(_) => panic!(
                "attendu : {what} ; dernier écran : {:#?}",
                self.views.borrow()
            ),
        }
    }

    /// Prochain flux ouvert par la chaîne audio.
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

/// Serveur affiché.
fn shown(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => None,
    }
}

/// Canal du serveur affiché.
fn channel<'a>(view: &'a AppView, name: &str) -> Option<&'a ChannelItem> {
    shown(view)?
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.name == name)
}
