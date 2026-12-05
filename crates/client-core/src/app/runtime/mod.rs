//! Moteur de l'application : une tâche Tokio qui tient le modèle, le
//! gestionnaire de serveurs, la chaîne audio et l'écoute de la touche de
//! push-to-talk, reçoit les actions de l'interface, lit les événements des
//! serveurs et de la chaîne audio, exécute les effets et publie l'écran à
//! jour.
//!
//! L'interface n'échange avec lui que par messages : elle envoie des
//! [`Intent`] sans jamais attendre, et lit le dernier [`AppView`] publié.

mod audio;
mod bridge;
mod execute;
mod input;
mod logs;
mod share;
mod share_exec;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::about::AboutInfo;
use super::audio_prefs::AudioPrefs;
use super::command::Purpose;
use super::intent::Intent;
use super::model::AppModel;
use super::time::TimeZoneChoice;
use super::view::AppView;
use crate::audio::{Devices, InputListener, system_devices};
use crate::identity::{Identity, IdentityError};
use crate::known_servers::{KnownServers, KnownServersError};
use crate::logs::LogTail;
use crate::media::ShareSupport;
use crate::passwords::SavedPasswords;
use crate::server_list::{ServerList, ServerListError};
use crate::servers::{ManagerOptions, RequestError, ServerId, ServerManager};
use audio::{AudioDriver, AudioEvent, AudioReport};
use bridge::VoiceBridge;
use input::InputDriver;
use logs::Exports;
use share::ShareDriver;
pub use share::{ShareBackend, VideoFeed};

/// Rafraîchissement du niveau du micro affiché (F20).
const LEVEL_REFRESH: Duration = Duration::from_millis(50);

/// Relecture du fichier des journaux, vue des journaux ouverte (F64).
const LOG_REFRESH: Duration = Duration::from_millis(300);

/// Réglages du lancement.
pub struct AppConfig {
    /// Dossier du client : identité, serveurs connus, liste des serveurs.
    pub data_dir: PathBuf,
    /// Fuseau d'affichage des dates.
    pub zone: TimeZoneChoice,
    /// Réglages du gestionnaire de serveurs.
    pub manager: ManagerOptions,
    /// Partage d'écran du système (F117, F129) ; `None` : ni partager ni
    /// regarder.
    pub share: Option<ShareBackend>,
    /// Construction du client et système, pour « À propos » et l'export des
    /// journaux (F147, F148).
    pub about: AboutInfo,
}

/// Échec du lancement.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    /// Identité locale illisible.
    #[error(transparent)]
    Identity(#[from] IdentityError),
    /// Fichier des serveurs connus illisible.
    #[error(transparent)]
    KnownServers(#[from] KnownServersError),
    /// Liste des serveurs illisible.
    #[error(transparent)]
    ServerList(#[from] ServerListError),
    /// La lecture des fichiers a été interrompue.
    #[error("lecture des fichiers du client interrompue")]
    Interrupted,
}

/// Accès de l'interface au moteur.
pub struct AppHandle {
    intents: mpsc::UnboundedSender<Intent>,
    views: watch::Receiver<Arc<AppView>>,
    video: VideoFeed,
    task: JoinHandle<()>,
    /// Boîte aux lettres de la chaîne de partage, pour provoquer en test ce
    /// que le réseau ou le système feraient.
    #[cfg(test)]
    share_probe: mpsc::UnboundedSender<share::Wake>,
}

impl AppHandle {
    /// Transmet une action de l'utilisateur ; ne bloque jamais. `false` si
    /// le moteur est arrêté.
    pub fn send(&self, intent: Intent) -> bool {
        self.intents.send(intent).is_ok()
    }

    /// Expéditeur des actions, clonable, pour les gestionnaires
    /// d'événements de l'interface.
    pub fn sender(&self) -> mpsc::UnboundedSender<Intent> {
        self.intents.clone()
    }

    /// Écrans publiés : le dernier est toujours disponible.
    pub fn views(&self) -> watch::Receiver<Arc<AppView>> {
        self.views.clone()
    }

    /// Image du partage regardé (F120), à part des écrans : seule la vue
    /// vidéo se redessine à chaque image.
    pub fn video(&self) -> VideoFeed {
        self.video.clone()
    }

    /// Provoque la perte de la session `screen` sous la chaîne (tests).
    #[cfg(test)]
    pub(crate) fn lose_screen_session(&self) {
        let _ = self.share_probe.send(share::Wake::LoseSession);
    }

    /// Arrête le moteur et ferme les connexions.
    pub async fn shutdown(self) {
        drop(self.intents);
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt du moteur de l'application : {error}");
        }
    }
}

/// Charge les fichiers du client, démarre le moteur et la connexion aux
/// serveurs enregistrés, sans écoute de la touche de push-to-talk (signalé
/// indisponible, F103). À appeler dans un runtime Tokio.
pub async fn launch(config: AppConfig) -> Result<AppHandle, LaunchError> {
    launch_with(config, Arc::new(system_devices()), None).await
}

/// Comme [`launch`], avec l'écoute de la touche de push-to-talk du système
/// (F101).
pub async fn launch_with_input(
    config: AppConfig,
    input: Box<dyn InputListener>,
) -> Result<AppHandle, LaunchError> {
    launch_with(config, Arc::new(system_devices()), Some(input)).await
}

/// Fichiers lus au lancement.
struct Loaded {
    identity: Identity,
    known: KnownServers,
    saved: ServerList,
    passwords: SavedPasswords,
    prefs: AudioPrefs,
    /// Réglages audio illisibles, remplacés par ceux par défaut.
    prefs_error: Option<String>,
}

/// Lancement sur des périphériques audio et une écoute de la touche donnés.
pub(crate) async fn launch_with(
    config: AppConfig,
    devices: Arc<Devices>,
    input: Option<Box<dyn InputListener>>,
) -> Result<AppHandle, LaunchError> {
    let dir = config.data_dir.clone();
    let loaded = tokio::task::spawn_blocking(move || load_files(&dir))
        .await
        .map_err(|_| LaunchError::Interrupted)??;
    let identity = Arc::new(loaded.identity);
    let (mut manager, voice) =
        ServerManager::new(Arc::clone(&identity), loaded.known, config.manager.clone());
    manager.keep_passwords(loaded.passwords);
    let mut model = AppModel::new(loaded.saved, config.zone);
    if let Some(backend) = config.share.clone() {
        model.set_share_support(share_support(backend).await?, true);
    }
    let key = identity.public_key().to_string();
    model.loaded(loaded.prefs, loaded.prefs_error, key);
    model.set_about(config.about, config.data_dir.clone());
    let (publish, views) = watch::channel(Arc::new(model.view(&manager)));
    let (intents, received) = mpsc::unbounded_channel();
    let (answers, answered) = mpsc::unbounded_channel();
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
        share,
    };
    let task = tokio::spawn(engine.run(received, answered));
    Ok(AppHandle {
        intents,
        views,
        video,
        task,
        #[cfg(test)]
        share_probe,
    })
}

/// F129 : partager dépend du système, lu hors des tâches Tokio. Regarder
/// dépend d'un décodeur, vérifié ensuite sans retarder la fenêtre.
async fn share_support(backend: ShareBackend) -> Result<ShareSupport, LaunchError> {
    tokio::task::spawn_blocking(move || backend.picker.support())
        .await
        .map_err(|_| LaunchError::Interrupted)
}

/// Lit les fichiers du client (appel bloquant) ; des réglages audio
/// illisibles sont remplacés par les valeurs par défaut, avec l'erreur, et
/// des mots de passe illisibles par aucun (ils seront redemandés).
fn load_files(dir: &std::path::Path) -> Result<Loaded, LaunchError> {
    let (identity, _) = Identity::load_or_create(dir)?;
    let (prefs, prefs_error) = match AudioPrefs::load(dir) {
        Ok(prefs) => (prefs, None),
        Err(error) => (AudioPrefs::default(), Some(error.to_string())),
    };
    Ok(Loaded {
        identity,
        known: KnownServers::load(dir)?,
        saved: ServerList::load(dir)?,
        passwords: load_passwords(dir),
        prefs,
        prefs_error,
    })
}

/// Mots de passe gardés (F130) ; un fichier illisible n'empêche pas le
/// lancement : les mots de passe seront redemandés. Appel bloquant.
pub(super) fn load_passwords(dir: &std::path::Path) -> SavedPasswords {
    SavedPasswords::load(dir).unwrap_or_else(|error| {
        tracing::warn!("{error}");
        SavedPasswords::empty(dir)
    })
}

/// Réponse à une requête revenue au moteur : un refus, ou un `ack` attendu
/// par le modèle ([`Purpose::wants_ack`]).
type Answer = (ServerId, Purpose, Result<(), RequestError>);

/// Modèle, gestionnaire, chaîne audio et canaux de la tâche du moteur.
struct Engine {
    model: AppModel,
    manager: ServerManager,
    identity: Arc<Identity>,
    options: ManagerOptions,
    audio: AudioDriver,
    /// Écoute de la touche de push-to-talk et des raccourcis (F101, F145).
    input: InputDriver,
    bridge: VoiceBridge,
    data_dir: PathBuf,
    publish: watch::Sender<Arc<AppView>>,
    answers: mpsc::UnboundedSender<Answer>,
    /// Lecture du fichier des journaux, leur vue affichée (F64, F149).
    log_tail: Option<LogTail>,
    /// Exports des journaux en cours d'écriture (F148).
    exports: Exports,
    /// Partage d'écran (F117–F125).
    share: ShareDriver,
}

impl Engine {
    async fn run(
        mut self,
        mut intents: mpsc::UnboundedReceiver<Intent>,
        mut answered: mpsc::UnboundedReceiver<Answer>,
    ) {
        let start = self.model.start();
        self.execute(start).await;
        self.publish_view();
        let mut level = tokio::time::interval(LEVEL_REFRESH);
        level.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut logs = tokio::time::interval(LOG_REFRESH);
        logs.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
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
            self.execute(commands).await;
            self.drive_audio().await;
            self.forget_logs();
            self.publish_view();
        }
        self.share.discard();
        self.share.close_screen().await;
        self.audio.stop(&mut self.bridge).await;
        self.manager.shutdown().await;
    }

    /// Changement publié par la chaîne audio : parole (F25), test du micro
    /// (F127), réduction de bruit (F126).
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

    /// Démarre, arrête ou règle la chaîne audio selon le modèle ; la touche
    /// de push-to-talk et les raccourcis sont écoutés pendant que la chaîne
    /// tourne, et sur l'onglet « Raccourcis ».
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
                tracing::warn!("chaîne audio : {error}");
                self.model.audio_failed(&error);
            }
            Some(AudioReport::DeviceRefused {
                input,
                output,
                error,
            }) => {
                tracing::warn!("périphérique audio : {error}");
                let commands = self.model.device_refused(input, output, &error);
                self.execute(commands).await;
            }
        }
    }

    fn publish_view(&self) {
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
