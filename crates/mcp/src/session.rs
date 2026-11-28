//! Connexion au serveur Disvoice, tenue par une tâche qui lit sans cesse
//! les événements du gestionnaire (reconnexion, connectés à jour) et
//! exécute les appels d'outils un par un.

use std::sync::Arc;

use anyhow::Context;
use disvoice_client_core::admin_tools::{ManagerLink, ToolReply, call_tool};
use disvoice_client_core::{
    ConnectRequest, Identity, KnownServers, ManagerOptions, ServerEvent, ServerEventKind, ServerId,
    ServerManager,
};
use disvoice_protocol::PublicKey;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Appels en attente : le LLM attend chaque réponse, une poignée suffit.
const PENDING_CALLS: usize = 8;

/// Appel d'outil transmis à la tâche de connexion.
struct Call {
    name: String,
    arguments: Value,
    reply: oneshot::Sender<ToolReply>,
}

/// Accès aux outils, partagé par les requêtes MCP.
#[derive(Clone)]
pub(crate) struct Session {
    calls: mpsc::Sender<Call>,
}

impl Session {
    /// Ajoute le serveur au gestionnaire et lance la tâche de connexion ;
    /// elle s'arrête quand toutes les copies de la session sont lâchées.
    pub(crate) fn start(
        identity: Identity,
        known: KnownServers,
        request: ConnectRequest,
    ) -> anyhow::Result<(Self, JoinHandle<()>)> {
        let key = identity.public_key();
        let options = ManagerOptions::default();
        // Le MCP ne rejoint jamais le vocal : les trames sont ignorées.
        let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
        let server = manager
            .add_server(request)
            .context("ajout du serveur au gestionnaire")?;
        let (calls, receiver) = mpsc::channel(PENDING_CALLS);
        let task = tokio::spawn(drive(manager, server, key, receiver));
        Ok((Self { calls }, task))
    }

    /// Exécute un appel d'outil et rend la réponse pour le LLM.
    pub(crate) async fn call(&self, name: String, arguments: Value) -> ToolReply {
        let (reply, answer) = oneshot::channel();
        let call = Call {
            name,
            arguments,
            reply,
        };
        if self.calls.send(call).await.is_err() {
            return stopped();
        }
        answer.await.unwrap_or_else(|_| stopped())
    }
}

fn stopped() -> ToolReply {
    ToolReply::Refused("connexion au serveur Disvoice arrêtée ; relancer le MCP.".to_owned())
}

async fn drive(
    mut manager: ServerManager,
    server: ServerId,
    key: PublicKey,
    mut calls: mpsc::Receiver<Call>,
) {
    loop {
        tokio::select! {
            call = calls.recv() => match call {
                Some(call) => {
                    let mut link = ManagerLink::new(&mut manager, server, key);
                    let reply = call_tool(&mut link, &call.name, call.arguments).await;
                    link.into_seen().iter().for_each(log_event);
                    // L'appelant a pu abandonner la requête.
                    let _ = call.reply.send(reply);
                }
                None => break,
            },
            event = manager.next_event() => match event {
                Some(event) => log_event(&event),
                None => break,
            },
        }
    }
    manager.shutdown().await;
}

/// Journalise l'état de la connexion (sur la sortie d'erreur).
fn log_event(event: &ServerEvent) {
    match &event.kind {
        ServerEventKind::Status(status) => tracing::info!("connexion au serveur : {status:?}"),
        ServerEventKind::Synchronized => tracing::info!("connecté, état synchronisé"),
        ServerEventKind::Message(_) | ServerEventKind::Voice(_) => {}
    }
}
