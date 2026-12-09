//! Couche fine autour du [`ServerManager`] : lire les événements, poster
//! et modifier les messages du bot dans son canal, appeler les outils
//! d'administration. Les événements lus pendant une requête sont gardés
//! dans l'ordre, pour passer ensuite par le filtre de `run`.

use std::collections::VecDeque;
use std::time::Duration;

use disvoice_client_core::admin_tools::{ManagerLink, ToolCall, ToolReply, call_tool, execute};
use disvoice_client_core::{
    PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerId, ServerManager,
    ServerState,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, MessageBody, MessageId, PublicKey, ServerMessage,
};
use serde_json::Value;
use tokio::time::Instant;

use crate::reply::split;

/// Attente maximale du retour d'un message posté par le bot.
const ECHO_WAIT: Duration = Duration::from_secs(5);

/// Connexion du bot à son serveur.
pub(crate) struct Session {
    manager: ServerManager,
    server: ServerId,
    key: PublicKey,
    channel: ChannelId,
    stash: VecDeque<ServerEvent>,
}

impl Session {
    pub(crate) fn new(
        manager: ServerManager,
        server: ServerId,
        key: PublicKey,
        channel: ChannelId,
    ) -> Self {
        Self {
            manager,
            server,
            key,
            channel,
            stash: VecDeque::new(),
        }
    }

    /// Prochain événement : d'abord ceux gardés pendant les requêtes.
    pub(crate) async fn next_event(&mut self) -> Option<ServerEvent> {
        match self.stash.pop_front() {
            Some(event) => Some(event),
            None => self.manager.next_event().await,
        }
    }

    /// Événement gardé, s'il y en a un.
    pub(crate) fn stashed(&mut self) -> Option<ServerEvent> {
        self.stash.pop_front()
    }

    /// Lit un événement du gestionnaire et le garde pour plus tard ; faux
    /// si le gestionnaire est fermé.
    pub(crate) async fn keep_next(&mut self) -> bool {
        match self.manager.next_event().await {
            Some(event) => {
                self.stash.push_back(event);
                true
            }
            None => false,
        }
    }

    /// État du serveur, une fois connecté.
    pub(crate) fn state(&self) -> Option<&ServerState> {
        self.manager.state(self.server)
    }

    /// Poste `text` (2 000 caractères au plus, non vide) et rend
    /// l'identifiant du message.
    pub(crate) async fn post(&mut self, text: &str) -> Option<MessageId> {
        let body = self.body(text)?;
        let message = ClientMessage::SendMessage {
            channel_id: self.channel,
            body: body.clone(),
            reply_to: None,
        };
        // Le retour peut arriver avant l'`ack` : il se cherche dans ce qui
        // est gardé à partir de maintenant.
        let start = self.stash.len();
        if !self.request(message).await {
            return None;
        }
        self.echo(&body, start).await
    }

    /// Poste un texte de longueur quelconque, en plusieurs messages.
    pub(crate) async fn post_all(&mut self, text: &str) {
        for piece in split(text) {
            self.post(&piece).await;
        }
    }

    /// Remplace le texte d'un message du bot.
    pub(crate) async fn edit(&mut self, message_id: MessageId, text: &str) {
        if let Some(body) = self.body(text) {
            self.request(ClientMessage::EditMessage { message_id, body })
                .await;
        }
    }

    /// Exécute un appel d'outil validé, sur le moteur partagé avec le MCP.
    pub(crate) async fn execute(&mut self, call: ToolCall) -> ToolReply {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let reply = execute(&mut link, call).await;
        self.stash.extend(link.into_seen());
        reply
    }

    /// Valide puis exécute un appel d'outil reçu du LLM.
    pub(crate) async fn call_tool(&mut self, name: &str, arguments: Value) -> ToolReply {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let reply = call_tool(&mut link, name, arguments).await;
        self.stash.extend(link.into_seen());
        reply
    }

    /// Ferme la connexion.
    pub(crate) async fn shutdown(self) {
        self.manager.shutdown().await;
    }

    fn body(&self, text: &str) -> Option<MessageBody> {
        match MessageBody::new(text) {
            Ok(body) => Some(body),
            Err(error) => {
                tracing::warn!("message du bot non envoyé : {error}");
                None
            }
        }
    }

    /// Envoie une requête et attend son `ack`, en gardant les événements.
    async fn request(&mut self, message: ClientMessage) -> bool {
        let pending = match self.manager.submit(self.server, message) {
            Ok(pending) => pending,
            Err(error) => {
                tracing::warn!("requête du bot non envoyée : {error}");
                return false;
            }
        };
        match self.answer(pending).await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("requête du bot refusée : {error}");
                false
            }
        }
    }

    async fn answer(&mut self, mut pending: PendingRequest) -> Result<(), RequestError> {
        loop {
            tokio::select! {
                biased;
                answer = &mut pending => return answer,
                kept = self.keep_next() => if !kept {
                    return Err(RequestError::Interrupted);
                },
            }
        }
    }

    /// Identifiant du message que le bot vient de poster, lu dans son
    /// retour `message_created` (gardé pour `run`, qui le retient).
    async fn echo(&mut self, body: &MessageBody, start: usize) -> Option<MessageId> {
        let me = self.state()?.user_id();
        let deadline = Instant::now() + ECHO_WAIT;
        let mut seen = start;
        loop {
            let found = self
                .stash
                .iter()
                .skip(seen)
                .find_map(|event| match &event.kind {
                    ServerEventKind::Message(ServerMessage::MessageCreated { message })
                        if message.author_id == me
                            && message.channel_id == self.channel
                            && message.body == *body =>
                    {
                        Some(message.id)
                    }
                    ServerEventKind::Message(_)
                    | ServerEventKind::Status(_)
                    | ServerEventKind::Synchronized
                    | ServerEventKind::Voice(_) => None,
                });
            if found.is_some() {
                return found;
            }
            seen = self.stash.len();
            match tokio::time::timeout_at(deadline, self.keep_next()).await {
                Ok(true) => {}
                Ok(false) | Err(_) => {
                    tracing::warn!("message du bot posté sans retour du serveur");
                    return None;
                }
            }
        }
    }
}
