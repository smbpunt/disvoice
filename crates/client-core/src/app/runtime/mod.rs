//! Moteur de l'application : une tâche Tokio qui tient le modèle et le
//! gestionnaire de serveurs, reçoit les actions de l'interface, lit les
//! événements des serveurs, exécute les effets et publie l'écran à jour.
//!
//! L'interface n'échange avec lui que par messages : elle envoie des
//! [`Intent`] sans jamais attendre, et lit le dernier [`AppView`] publié.

mod execute;

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::command::Purpose;
use super::intent::Intent;
use super::model::AppModel;
use super::time::TimeZoneChoice;
use super::view::AppView;
use crate::identity::{Identity, IdentityError};
use crate::known_servers::{KnownServers, KnownServersError};
use crate::server_list::{ServerList, ServerListError};
use crate::servers::{ManagerOptions, RequestError, ServerId, ServerManager};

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
    let dir = config.data_dir.clone();
    let (identity, known, saved) = tokio::task::spawn_blocking(move || {
        let (identity, _) = Identity::load_or_create(&dir)?;
        let known = KnownServers::load(&dir)?;
        let saved = ServerList::load(&dir)?;
        Ok::<_, LaunchError>((identity, known, saved))
    })
    .await
    .map_err(|_| LaunchError::Interrupted)??;
    let (manager, voice) = ServerManager::new(Arc::new(identity), known, config.manager);
    // Le vocal passera par l'interface avec T5 : rien ne lit ni n'émet de
    // trames pour l'instant.
    drop(voice);
    let model = AppModel::new(saved, config.zone);
    let (publish, views) = watch::channel(Arc::new(model.view(&manager)));
    let (intents, received) = mpsc::unbounded_channel();
    let (failures, failed) = mpsc::unbounded_channel();
    let engine = Engine {
        model,
        manager,
        data_dir: config.data_dir,
        publish,
        failures,
    };
    let task = tokio::spawn(engine.run(received, failed));
    Ok(AppHandle {
        intents,
        views,
        task,
    })
}

/// Requête refusée ou interrompue, revenue au moteur.
type Failure = (ServerId, Purpose, RequestError);

/// Modèle, gestionnaire et canaux de la tâche du moteur.
struct Engine {
    model: AppModel,
    manager: ServerManager,
    data_dir: PathBuf,
    publish: watch::Sender<Arc<AppView>>,
    failures: mpsc::UnboundedSender<Failure>,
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
            };
            self.execute(commands).await;
            self.publish_view();
        }
        self.manager.shutdown().await;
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
