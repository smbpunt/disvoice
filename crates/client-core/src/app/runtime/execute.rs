//! Exécution des effets demandés par le modèle. Aucune attente de réponse
//! réseau ici : les requêtes partent, leurs refus reviennent par un canal.

use super::Engine;
use crate::app::command::Command;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{RequestError, ServerId};

impl Engine {
    /// Exécute les effets dans l'ordre.
    pub(super) async fn execute(&mut self, commands: Vec<Command>) {
        for command in commands {
            self.execute_one(command).await;
        }
    }

    async fn execute_one(&mut self, command: Command) {
        match command {
            Command::Connect { request, origin } => {
                let saved = SavedServer {
                    address: request.address.clone(),
                    nickname: request.nickname.clone(),
                };
                let result = self.manager.add_server(request);
                self.model.server_added(saved, origin, result);
            }
            Command::Request {
                server,
                message,
                purpose,
            } => match self.manager.submit(server, message) {
                Ok(pending) => {
                    let failures = self.failures.clone();
                    tokio::spawn(async move {
                        if let Err(error) = pending.await {
                            // Moteur arrêté : plus personne à prévenir.
                            let _ = failures.send((server, purpose, error));
                        }
                    });
                }
                Err(error) => self.model.request_failed(server, purpose, &error),
            },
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
        let saved = tokio::task::spawn_blocking(move || list.save(&dir)).await;
        let error = match saved {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        };
        tracing::warn!("liste des serveurs non enregistrée : {error}");
        self.model.notice = Some(format!("Liste des serveurs non enregistrée : {error}"));
    }
}
