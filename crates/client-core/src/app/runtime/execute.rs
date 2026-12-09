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
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::library::Library;
use crate::i18n::{ErrorText, Lang, SavedFile, SettingsLabel, SettingsText, Translated};
use disvoice_protocol::{ChannelId, ClientMessage, HistoryAnchor};

use crate::app::command::{Command, Origin, Purpose};
use crate::audio::list_devices;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::identity::{Identity, ImportMode};
use crate::known_servers::KnownServers;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{PendingRequest, RequestError, ServerId, ServerManager};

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
            Command::FetchHistory {
                server,
                channel,
                anchor,
            } => self.fetch_history(server, channel, anchor),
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
                    return self.model.join_failed(server, &error, &self.manager);
                }
            }
            Command::LeaveVoice => self.manager.leave_voice(),
            Command::Cue(kind) => self.audio.cue(kind, &self.model.prefs.audio),
            Command::SaveAudio(prefs) => self.save_audio(*prefs).await,
            Command::SaveInterface(prefs) => self.save_interface(prefs).await,
            Command::MicTest(action) => self.audio.mic_test(action),
            Command::ListDevices => {
                let devices = list_devices(self.audio.devices()).await;
                self.model.devices_listed(devices);
            }
            Command::ExportIdentity(path) => self.export_identity(path).await,
            Command::ImportIdentity(path) => return self.import_identity(path).await,
            Command::Share(command) => return self.share_command(command).await,
            Command::ExportLogs(request) => self.export_logs(*request),
            Command::SaveVisit(prefs) => self.save_visit(prefs).await,
            Command::SaveLibrary(library) => self.save_library(*library).await,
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
        let pending = self.manager.submit(server, message);
        self.submitted(server, purpose, pending);
    }

    /// Demande une page d'historique (F32, F214) ; la fenêtre du canal
    /// retient la page attendue.
    fn fetch_history(&mut self, server: ServerId, channel: ChannelId, anchor: HistoryAnchor) {
        let pending = self.manager.fetch_history(server, channel, anchor);
        self.submitted(server, Purpose::of_history(channel, anchor), pending);
    }

    /// Requête partie (ou refusée avant de partir) : sa réponse reviendra
    /// au moteur si le modèle l'attend.
    fn submitted(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        pending: Result<PendingRequest, RequestError>,
    ) {
        match pending {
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
        let saved = translated(
            move || list.save(&dir),
            |error, lang| ErrorText::ServerList(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Servers, &error);
        }
    }

    /// Enregistre les réglages audio hors de la tâche asynchrone.
    async fn save_audio(&mut self, prefs: AudioPrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::AudioPrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Audio, &error);
        }
    }

    /// Enregistre les réglages d'interface hors de la tâche asynchrone
    /// (F161, F186).
    async fn save_interface(&mut self, prefs: InterfacePrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::InterfacePrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Interface, &error);
        }
    }

    /// Enregistre le rangement de « Vos serveurs » hors de la tâche
    /// asynchrone, dans le dossier du client seulement (F179).
    async fn save_library(&mut self, library: Library) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || library.save(&dir),
            |error, lang| ErrorText::Library(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Library, &error);
        }
    }

    /// Export de l'identité (F03).
    async fn export_identity(&mut self, path: PathBuf) {
        let identity = Arc::clone(&self.identity);
        let target = path.clone();
        let shown = path.display().to_string();
        let outcome = translated(
            move || identity.export_to(&target),
            |error, lang| ErrorText::Identity(error).text(lang),
        )
        .await
        .map(|()| Translated::new(|lang| SettingsText::IdentityExported(shown.clone()).text(lang)))
        .map_err(|error| {
            Translated::new(|lang| {
                SettingsText::ExportFailed(error.text(lang).to_owned()).text(lang)
            })
        });
        self.model.identity_finished(outcome);
    }

    /// Import de l'identité (F03) : elle remplace l'actuelle, puis toutes
    /// les connexions sont refaites avec elle.
    async fn import_identity(&mut self, path: PathBuf) -> Vec<Command> {
        let (identity, known) = match read_import(path, self.data_dir.clone()).await {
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
        let passwords =
            match tokio::task::spawn_blocking(move || super::files::load_passwords(&dir)).await {
                Ok(passwords) => passwords,
                Err(error) => return self.import_failed(Translated::new(|_| error.to_string())),
            };
        self.manager.keep_passwords(passwords);
        self.identity = identity;
        let commands = self
            .model
            .identity_switched(self.identity.public_key().to_string());
        let done = Translated::new(|lang| SettingsLabel::IdentityImported.text(lang).to_owned());
        self.model.identity_finished(Ok(done));
        commands
    }

    fn import_failed(&mut self, error: Translated) -> Vec<Command> {
        let text = Translated::new(|lang| {
            SettingsText::ImportFailed(error.text(lang).to_owned()).text(lang)
        });
        self.model.identity_finished(Err(text));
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

/// Identité importée, puis serveurs connus relus, hors des tâches
/// asynchrones.
async fn read_import(path: PathBuf, dir: PathBuf) -> Result<(Identity, KnownServers), Translated> {
    let data = dir.clone();
    let imported = move || Identity::import(&path, &data, ImportMode::Replace);
    let identity = translated(imported, |error, lang| {
        ErrorText::Identity(error).text(lang)
    })
    .await?;
    let known = translated(
        move || KnownServers::load(&dir),
        |error, lang| ErrorText::KnownServers(error).text(lang),
    )
    .await?;
    Ok((identity, known))
}

/// Appel aux fichiers hors des tâches asynchrones ; l'erreur est expliquée
/// dans chaque langue par `explain`, l'interruption de l'appel reprise
/// telle quelle.
pub(super) async fn translated<T, E, F>(
    call: F,
    explain: fn(&E, Lang) -> String,
) -> Result<T, Translated>
where
    T: Send + 'static,
    E: Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(call).await {
        Ok(result) => result.map_err(|error| Translated::new(|lang| explain(&error, lang))),
        Err(error) => Err(Translated::new(|_| error.to_string())),
    }
}
