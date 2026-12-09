//! Clients du banc : vrais clients `client-core` (TLS, WebSocket,
//! signature), identités gardées dans le dossier du banc pour se
//! reconnecter d'un démarrage du serveur à l'autre.

use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, MessageBody, Nickname, RequestId, SearchQuery,
    SearchScope, ServerMessage,
};

/// Le serveur ralentit une session au-delà de 10 requêtes par seconde
/// (`ThrottlePolicy::SIGNALING`) : le banc n'en envoie pas plus de 8 par
/// session.
pub(crate) const MIN_GAP: Duration = Duration::from_millis(125);

/// Délai maximal d'une réponse.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Identité du client `name` (créée au premier appel).
pub(crate) fn identity(root: &Path, name: &str) -> Result<Identity> {
    let dir = root.join("ids").join(name);
    std::fs::create_dir_all(&dir)?;
    Ok(Identity::load_or_create(&dir)?.0)
}

/// Connecte le client `name`.
pub(crate) async fn connect_as(root: &Path, name: &str, server: SocketAddr) -> Result<Connection> {
    let identity = identity(root, name)?;
    let request = ConnectRequest {
        address: ServerAddress::new(&server.ip().to_string(), server.port())?,
        nickname: Nickname::new(name)?,
        password: None,
    };
    let known_dir = root.join("known");
    std::fs::create_dir_all(&known_dir)?;
    let mut known = KnownServers::load(&known_dir)?;
    connect(&request, &identity, &mut known)
        .await
        .with_context(|| format!("connexion de {name}"))
}

/// Ce que le banc retient d'un message du serveur.
enum Seen {
    Ack(RequestId),
    Refused(Option<RequestId>, ErrorCode),
    /// Page de recherche, avec son nombre de résultats.
    Page(usize),
    /// Événement sans intérêt pour la mesure.
    Other,
}

fn seen(message: ServerMessage) -> Seen {
    match message {
        ServerMessage::Ack { request_id } => Seen::Ack(request_id),
        ServerMessage::Error { request_id, error } => Seen::Refused(request_id, error),
        ServerMessage::SearchResults { messages, .. } => Seen::Page(messages.len()),
        ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::RoleChanged { .. }
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::DefaultBitrateChanged { .. }
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. }
        | ServerMessage::ShareBitrateChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History { .. }
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::Reactors { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::Config { .. }
        | ServerMessage::ConfigPlan { .. }
        | ServerMessage::ConfigApplied { .. } => Seen::Other,
    }
}

/// Envoie une requête et lit jusqu'à son `ack` (et, pour une recherche,
/// jusqu'à sa page) ; les autres messages sont jetés. Rend le nombre de
/// résultats d'une recherche.
async fn exchange(connection: &mut Connection, request: ClientMessage) -> Result<usize> {
    let wants_page = matches!(request, ClientMessage::SearchMessages { .. });
    let id = connection.send(request).await?;
    let (mut acked, mut page) = (false, None);
    let reading = async {
        while !acked || (wants_page && page.is_none()) {
            match seen(connection.next_message().await?) {
                Seen::Ack(request_id) => acked |= request_id == id,
                Seen::Refused(Some(request_id), error) if request_id == id => {
                    bail!("requête refusée : {error:?}")
                }
                Seen::Refused(..) | Seen::Other => {}
                Seen::Page(found) => page = Some(found),
            }
        }
        Ok(page.unwrap_or(0))
    };
    tokio::time::timeout(TIMEOUT, reading).await?
}

/// Recherche : durée jusqu'à l'`ack` et la page, et nombre de résultats.
pub(crate) async fn search(
    connection: &mut Connection,
    scope: SearchScope,
    text: &str,
) -> Result<(Duration, usize)> {
    let request = ClientMessage::SearchMessages {
        scope,
        query: SearchQuery::new(text)?,
        before: None,
    };
    let started = Instant::now();
    let found = exchange(connection, request).await?;
    Ok((started.elapsed(), found))
}

/// Envoi d'un message : durée jusqu'à l'`ack` (message écrit, index
/// compris, et diffusé).
pub(crate) async fn send(
    connection: &mut Connection,
    channel_id: ChannelId,
    body: &str,
) -> Result<Duration> {
    let request = ClientMessage::SendMessage {
        channel_id,
        body: MessageBody::new(body)?,
        reply_to: None,
    };
    let started = Instant::now();
    exchange(connection, request).await?;
    Ok(started.elapsed())
}

/// Sessions utilisées à tour de rôle, chacune au plus toutes les
/// `MIN_GAP`.
pub(crate) struct Pool {
    sessions: Vec<(Connection, Instant)>,
    next: usize,
}

impl Pool {
    pub(crate) async fn connect(root: &Path, names: &[String], server: SocketAddr) -> Result<Self> {
        let mut sessions = Vec::new();
        for name in names {
            let connection = connect_as(root, name, server).await?;
            sessions.push((connection, Instant::now()));
        }
        Ok(Self { sessions, next: 0 })
    }

    /// Prochaine session, après avoir attendu son tour.
    pub(crate) async fn take(&mut self) -> &mut Connection {
        let index = self.next;
        self.next = (self.next + 1) % self.sessions.len();
        let (connection, last) = &mut self.sessions[index];
        tokio::time::sleep_until((*last + MIN_GAP).into()).await;
        *last = Instant::now();
        connection
    }

    /// Rend les sessions, pour les confier chacune à une tâche.
    pub(crate) fn into_connections(self) -> Vec<Connection> {
        self.sessions.into_iter().map(|(c, _)| c).collect()
    }

    pub(crate) async fn close(self) -> Result<()> {
        for connection in self.into_connections() {
            connection.close().await?;
        }
        Ok(())
    }
}
