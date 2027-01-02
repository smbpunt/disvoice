//! Connection to the Disvoice server, held by a task that keeps reading
//! the manager's events (reconnection, connected users up to date) and
//! runs tool calls one at a time.

use std::sync::Arc;

use anyhow::Context;
use disvoice_client_core::admin_tools::{ManagerLink, ToolReply, call_tool, stop_reason};
use disvoice_client_core::{
    ConnectRequest, ConnectionStatus, Identity, KnownServers, ManagerOptions, ServerEvent,
    ServerEventKind, ServerId, ServerManager,
};
use disvoice_protocol::PublicKey;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Pending calls: the LLM waits for each reply, a handful is enough.
const PENDING_CALLS: usize = 8;

/// Tool call handed to the connection task.
struct Call {
    name: String,
    arguments: Value,
    reply: oneshot::Sender<ToolReply>,
}

/// Access to the tools, shared by MCP requests.
#[derive(Clone)]
pub(crate) struct Session {
    calls: mpsc::Sender<Call>,
}

impl Session {
    /// Adds the server to the manager and starts the connection task;
    /// it stops when every copy of the session is dropped.
    pub(crate) fn start(
        identity: Identity,
        known: KnownServers,
        request: ConnectRequest,
    ) -> anyhow::Result<(Self, JoinHandle<()>)> {
        let key = identity.public_key();
        let options = ManagerOptions::default();
        // The MCP never joins voice: frames are ignored.
        let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
        let server = manager
            .add_server(request)
            .context("ajout du serveur au gestionnaire")?;
        let (calls, receiver) = mpsc::channel(PENDING_CALLS);
        let task = tokio::spawn(drive(manager, server, key, receiver));
        Ok((Self { calls }, task))
    }

    /// Runs a tool call and returns the reply for the LLM.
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
                    link.into_seen().iter().for_each(|event| log_event(event, key));
                    // The caller may have abandoned the request.
                    let _ = call.reply.send(reply);
                }
                None => break,
            },
            event = manager.next_event() => match event {
                Some(event) => log_event(&event, key),
                None => break,
            },
        }
    }
    manager.shutdown().await;
}

/// Logs the connection state (on standard error); for a connection stopped for
/// good, in the words of a refused tool.
fn log_event(event: &ServerEvent, key: PublicKey) {
    match &event.kind {
        ServerEventKind::Status(ConnectionStatus::Stopped(reason)) => {
            tracing::error!("server connection stopped: {}", stop_reason(reason, key));
        }
        ServerEventKind::Status(status) => tracing::info!("server connection: {status:?}"),
        ServerEventKind::Synchronized => tracing::info!("connected, state synchronized"),
        ServerEventKind::Message(_) | ServerEventKind::Voice(_) => {}
    }
}
