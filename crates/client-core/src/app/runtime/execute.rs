//! Exécution des effets demandés par le modèle. Aucune attente de réponse
//! réseau ici : les requêtes partent, leurs refus reviennent par un canal.
//! Les fichiers (liste des serveurs, réglages, identité) sont lus et écrits
//! hors des tâches asynchrones.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use super::Engine;
use super::bridge::VoiceBridge;
use crate::app::audio_prefs::AudioPrefs;
use disvoice_protocol::ClientMessage;

use crate::app::command::{Command, Origin, Purpose};
use crate::audio::list_devices;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::identity::{Identity, ImportMode};
use crate::known_servers::KnownServers;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{RequestError, ServerId, ServerManager};

impl Engine {
    /// Exécute les effets dans l'ordre, puis ceux qu'ils entraînent. Avant
    /// chacun, le gestionnaire (même tout juste remplacé) reprend mon état
    /// micro/casque, pour `join_voice` et `set_self_voice` (F140).
    pub(super) async fn execute(&mut self, commands: Vec<Command>) {
        let mut queue = VecDeque::from(commands);
        loop {
            self.manager.set_self_voice(self.model.self_voice());
            let Some(command) = queue.pop_front() else {
                break;
            };
            queue.extend(self.execute_one(command).await);
        }
    }

    async fn execute_one(&mut self, command: Command) -> Vec<Command> {
        match command {
            Command::Connect {
                request,
                origin,
                pin,
            } => self.connect(request, origin, pin),
            Command::Request {
                server,
                message,
                purpose,
            } => self.request(server, message, purpose),
            Command::MarkRead {
                server,
                channel,
                message,
            } => {
                // Un marquage perdu se refait au prochain message lu.
                if let Err(error) = self.manager.mark_read(server, channel, message) {
                    tracing::debug!("marquage comme lu impossible : {error}");
                }
            }
            Command::Reconnect(server) => {
                let result = self.manager.reconnect(server).await;
                self.restarted(server, result);
            }
            Command::ReconnectWithPassword { server, password } => {
                let result = self.manager.reconnect_with_password(server, password).await;
                self.restarted(server, result);
            }
            Command::TrustCertificate { server, presented } => {
                let result = self.manager.trust_certificate(server, presented).await;
                self.restarted(server, result);
            }
            Command::Remove(server) => {
                self.manager.remove_server(server).await;
            }
            Command::SaveServers(list) => self.save_servers(list).await,
            Command::JoinVoice { server, channel } => {
                if let Err(error) = self.manager.join_voice(server, channel) {
                    self.model.join_failed(server, &error);
                }
            }
            Command::LeaveVoice => self.manager.leave_voice(),
            Command::Cue(kind) => self.audio.cue(kind, &self.model.prefs.audio),
            Command::SaveAudio(prefs) => self.save_audio(*prefs).await,
            Command::MicTest(action) => self.audio.mic_test(action),
            Command::ListDevices => {
                let devices = list_devices(self.audio.devices()).await;
                self.model.devices_listed(devices);
            }
            Command::ExportIdentity(path) => self.export_identity(path).await,
            Command::ImportIdentity(path) => return self.import_identity(path).await,
            Command::Share(command) => return self.share_command(command).await,
            Command::ExportLogs(request) => self.export_logs(*request),
        }
        Vec::new()
    }

    /// Ajoute un serveur au gestionnaire, avec l'empreinte d'un lien
    /// d'invitation s'il y en a une (F107).
    fn connect(&mut self, request: ConnectRequest, origin: Origin, pin: Option<Fingerprint>) {
        let saved = SavedServer {
            address: request.address.clone(),
            nickname: request.nickname.clone(),
        };
        let result = self.manager.add_server_pinned(request, pin);
        self.model.server_added(saved, origin, result);
    }

    /// Envoie une requête ; son refus éventuel, ou son `ack` si le modèle
    /// l'attend, reviendra au moteur.
    pub(super) fn request(&mut self, server: ServerId, message: ClientMessage, purpose: Purpose) {
        match self.manager.submit(server, message) {
            Ok(pending) => {
                let answers = self.answers.clone();
                tokio::spawn(async move {
                    let result = pending.await;
                    if result.is_err() || purpose.wants_ack() {
                        // Moteur arrêté : plus personne à prévenir.
                        let _ = answers.send((server, purpose, result));
                    }
                });
            }
            Err(error) => {
                // Rendu par le même chemin qu'un refus du serveur.
                let _ = self.answers.send((server, purpose, Err(error)));
            }
        }
    }

    /// Relance refusée : le modèle reprend l'état réel de la connexion.
    fn restarted(&mut self, server: ServerId, result: Result<(), RequestError>) {
        let Err(error) = result else {
            return;
        };
        tracing::warn!("relance de la connexion impossible : {error}");
        if let Some(status) = self.manager.status(server).cloned() {
            self.model.status_changed(server, &status);
        }
    }

    /// Enregistre la liste hors de la tâche asynchrone (F05).
    async fn save_servers(&mut self, list: ServerList) {
        let dir = self.data_dir.clone();
        if let Err(error) = blocking(move || list.save(&dir)).await {
            self.model
                .save_failed("Liste des serveurs non enregistrée", &error);
        }
    }

    /// Enregistre les réglages audio hors de la tâche asynchrone.
    async fn save_audio(&mut self, prefs: AudioPrefs) {
        let dir = self.data_dir.clone();
        if let Err(error) = blocking(move || prefs.save(&dir)).await {
            self.model
                .save_failed("Réglages audio non enregistrés", &error);
        }
    }

    /// Export de l'identité (F03).
    async fn export_identity(&mut self, path: PathBuf) {
        let identity = Arc::clone(&self.identity);
        let target = path.clone();
        let outcome = blocking(move || identity.export_to(&target))
            .await
            .map(|()| format!("Identité exportée vers {}", path.display()))
            .map_err(|error| format!("Export impossible : {error}"));
        self.model.identity_finished(outcome);
    }

    /// Import de l'identité (F03) : elle remplace l'actuelle, puis toutes
    /// les connexions sont refaites avec elle.
    async fn import_identity(&mut self, path: PathBuf) -> Vec<Command> {
        let dir = self.data_dir.clone();
        let result = blocking(move || {
            let identity = Identity::import(&path, &dir, ImportMode::Replace)
                .map_err(|error| error.to_string())?;
            let known = KnownServers::load(&dir).map_err(|error| error.to_string())?;
            Ok::<_, String>((identity, known))
        })
        .await;
        let (identity, known) = match result {
            Ok(loaded) => loaded,
            Err(error) => return self.import_failed(error),
        };
        let identity = Arc::new(identity);
        let (manager, voice) =
            ServerManager::new(Arc::clone(&identity), known, self.options.clone());
        self.audio.stop(&mut self.bridge).await;
        self.model.audio_stopped();
        self.bridge = VoiceBridge::new(voice);
        let previous = std::mem::replace(&mut self.manager, manager);
        // Relus une fois les dernières écritures de l'ancien gestionnaire
        // faites, avant toute connexion du nouveau.
        previous.shutdown().await;
        let dir = self.data_dir.clone();
        let passwords = match tokio::task::spawn_blocking(move || super::load_passwords(&dir)).await
        {
            Ok(passwords) => passwords,
            Err(error) => return self.import_failed(error.to_string()),
        };
        self.manager.keep_passwords(passwords);
        self.identity = identity;
        let commands = self
            .model
            .identity_switched(self.identity.public_key().to_string());
        self.model
            .identity_finished(Ok("Identité importée : reconnexion aux serveurs".to_owned()));
        commands
    }

    fn import_failed(&mut self, error: String) -> Vec<Command> {
        self.model
            .identity_finished(Err(format!("Import impossible : {error}")));
        Vec::new()
    }
}

/// Appel aux fichiers hors des tâches asynchrones ; l'erreur, ou
/// l'interruption de l'appel, est rendue en texte.
pub(super) async fn blocking<T, E, F>(call: F) -> Result<T, String>
where
    T: Send + 'static,
    E: std::fmt::Display + Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(call).await {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}
