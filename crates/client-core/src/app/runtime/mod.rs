//! Moteur de l'application : une tâche Tokio qui tient le modèle, le
//! gestionnaire de serveurs et la chaîne audio, reçoit les actions de
//! l'interface, lit les événements des serveurs et de l'activation vocale,
//! exécute les effets et publie l'écran à jour.
//!
//! L'interface n'échange avec lui que par messages : elle envoie des
//! [`Intent`] sans jamais attendre, et lit le dernier [`AppView`] publié.

mod audio;
mod bridge;
mod execute;
mod logs;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::audio_prefs::AudioPrefs;
use super::command::Purpose;
use super::intent::Intent;
use super::model::AppModel;
use super::time::TimeZoneChoice;
use super::view::AppView;
use crate::audio::{Devices, system_devices};
use crate::identity::{Identity, IdentityError};
use crate::known_servers::{KnownServers, KnownServersError};
use crate::logs::LogTail;
use crate::server_list::{ServerList, ServerListError};
use crate::servers::{ManagerOptions, RequestError, ServerId, ServerManager};
use audio::{AudioDriver, AudioReport};
use bridge::VoiceBridge;

/// Rafraîchissement du niveau du micro affiché (F20).
const LEVEL_REFRESH: Duration = Duration::from_millis(50);

/// Relecture du fichier des journaux, onglet « Journaux » ouvert (F64).
const LOG_REFRESH: Duration = Duration::from_millis(300);

/// Réglages du lancement.
pub struct AppConfig {
    /// Dossier du client : identité, serveurs connus, liste des serveurs.
    pub data_dir: PathBuf,
    /// Fuseau d'affichage des dates.
    pub zone: TimeZoneChoice,
    /// Réglages du gestionnaire de serveurs.
    pub manager: ManagerOptions,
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
    task: JoinHandle<()>,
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

    /// Arrête le moteur et ferme les connexions.
    pub async fn shutdown(self) {
        drop(self.intents);
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt du moteur de l'application : {error}");
        }
    }
}

/// Charge les fichiers du client, démarre le moteur et la connexion aux
/// serveurs enregistrés. À appeler dans un runtime Tokio.
pub async fn launch(config: AppConfig) -> Result<AppHandle, LaunchError> {
    launch_with(config, Arc::new(system_devices())).await
}

/// Fichiers lus au lancement.
struct Loaded {
    identity: Identity,
    known: KnownServers,
    saved: ServerList,
    prefs: AudioPrefs,
    /// Réglages audio illisibles, remplacés par ceux par défaut.
    prefs_error: Option<String>,
}

/// Lancement sur des périphériques audio donnés.
pub(crate) async fn launch_with(
    config: AppConfig,
    devices: Arc<Devices>,
) -> Result<AppHandle, LaunchError> {
    let dir = config.data_dir.clone();
    let loaded = tokio::task::spawn_blocking(move || load_files(&dir))
        .await
        .map_err(|_| LaunchError::Interrupted)??;
    let identity = Arc::new(loaded.identity);
    let (manager, voice) =
        ServerManager::new(Arc::clone(&identity), loaded.known, config.manager.clone());
    let mut model = AppModel::new(loaded.saved, config.zone);
    model.loaded(
        loaded.prefs,
        loaded.prefs_error,
        identity.public_key().to_string(),
    );
    let (publish, views) = watch::channel(Arc::new(model.view(&manager)));
    let (intents, received) = mpsc::unbounded_channel();
    let (failures, failed) = mpsc::unbounded_channel();
    let engine = Engine {
        model,
        manager,
        identity,
        options: config.manager,
        audio: AudioDriver::new(devices),
        bridge: VoiceBridge::new(voice),
        data_dir: config.data_dir,
        publish,
        failures,
        log_tail: None,
    };
    let task = tokio::spawn(engine.run(received, failed));
    Ok(AppHandle {
        intents,
        views,
        task,
    })
}

/// Lit les fichiers du client (appel bloquant) ; des réglages audio
/// illisibles sont remplacés par les valeurs par défaut, avec l'erreur.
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
        prefs,
        prefs_error,
    })
}

/// Requête refusée ou interrompue, revenue au moteur.
type Failure = (ServerId, Purpose, RequestError);

/// Modèle, gestionnaire, chaîne audio et canaux de la tâche du moteur.
struct Engine {
    model: AppModel,
    manager: ServerManager,
    identity: Arc<Identity>,
    options: ManagerOptions,
    audio: AudioDriver,
    bridge: VoiceBridge,
    data_dir: PathBuf,
    publish: watch::Sender<Arc<AppView>>,
    failures: mpsc::UnboundedSender<Failure>,
    /// Lecture du fichier des journaux, onglet « Journaux » ouvert (F64).
    log_tail: Option<LogTail>,
}

impl Engine {
    async fn run(
        mut self,
        mut intents: mpsc::UnboundedReceiver<Intent>,
        mut failed: mpsc::UnboundedReceiver<Failure>,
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
                    self.model.handle_event(&event, &self.manager)
                }
                Some((server, purpose, error)) = failed.recv() => {
                    self.model.request_failed(server, purpose, &error);
                    Vec::new()
                }
                speaking = self.audio.next_speaking() => {
                    self.model.speaking_changed(speaking, &self.manager)
                }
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
        self.audio.stop(&mut self.bridge).await;
        self.manager.shutdown().await;
    }

    /// Démarre, arrête ou règle la chaîne audio selon le modèle.
    async fn drive_audio(&mut self) {
        let plan = self.model.audio_plan(&self.manager);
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
