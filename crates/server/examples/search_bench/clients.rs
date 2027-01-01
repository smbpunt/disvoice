//! Bench clients: real `client-core` clients (TLS, WebSocket,
//! signature), identities kept in the bench folder to reconnect
//! from one server start to the next.

use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, Emoji, ErrorCode, History, HistoryAnchor, HistoryState, MessageBody,
    MessageId, Nickname, RequestId, SearchQuery, SearchScope, ServerMessage,
};

/// The server throttles a session beyond 10 requests per second
/// (`ThrottlePolicy::SIGNALING`): the bench sends no more than 8 per
/// session.
pub(crate) const MIN_GAP: Duration = Duration::from_millis(125);

/// Maximum delay of a response.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Identity of client `name` (created on the first call).
pub(crate) fn identity(root: &Path, name: &str) -> Result<Identity> {
    let dir = root.join("ids").join(name);
    std::fs::create_dir_all(&dir)?;
    Ok(Identity::load_or_create(&dir)?.0)
}

/// Connects client `name`.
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
        .with_context(|| format!("connection of {name}"))
}

/// Page received (search or history): identifiers, from newest
/// to oldest, and whether any remain on that side.
pub(crate) struct Page {
    pub(crate) ids: Vec<MessageId>,
    pub(crate) more: bool,
}

impl Page {
    fn of(messages: &[disvoice_protocol::ChatMessage], state: HistoryState) -> Self {
        Self {
            ids: messages.iter().map(|message| message.id).collect(),
            more: state == HistoryState::More,
        }
    }
}

/// Outcome of a request.
pub(crate) enum Answer {
    /// Acknowledged, with its page if one comes.
    Done(Option<Page>),
    /// Refused by the server.
    Refused(ErrorCode),
}

/// What the bench keeps of a server message.
enum Seen {
    Ack(RequestId),
    Refused(Option<RequestId>, ErrorCode),
    /// Search or history page.
    Page(Page),
    /// Event irrelevant to the measurement.
    Other,
}

fn seen(message: ServerMessage) -> Seen {
    match message {
        ServerMessage::Ack { request_id } => Seen::Ack(request_id),
        ServerMessage::Error { request_id, error } => Seen::Refused(request_id, error),
        ServerMessage::SearchResults { messages, state } => Seen::Page(Page::of(&messages, state)),
        ServerMessage::History(History {
            messages, older, ..
        }) => Seen::Page(Page::of(&messages, older)),
        ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(_)
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::Settings(_)
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeechRightChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. }
        | ServerMessage::Video(_)
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::Reactors { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::Config(_)
        // Protocol 6 (files, GIFs, storage): not followed yet.
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs { .. }
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::Storage { .. }
        | ServerMessage::CleanupPlan { .. }
        | ServerMessage::CleanupApplied { .. }
        | ServerMessage::HistoryReset { .. }
        | ServerMessage::StorageAlert { .. }
        | ServerMessage::Profile(_)
        | ServerMessage::Playback(_)
        | ServerMessage::Members(_)
        | ServerMessage::Direct(_)
        | ServerMessage::LinkPreview(_)
        | ServerMessage::Priority(_)
        | ServerMessage::Theme(_) => Seen::Other,
    }
}

/// Sends a request and reads until its `ack` (and, for a search
/// or a history, until its page) or its refusal; other messages
/// are dropped.
pub(crate) async fn ask(connection: &mut Connection, request: ClientMessage) -> Result<Answer> {
    let wants_page = matches!(
        request,
        ClientMessage::SearchMessages { .. } | ClientMessage::FetchHistory { .. }
    );
    let id = connection.send(request).await?;
    let (mut acked, mut page) = (false, None);
    let reading = async {
        while !acked || (wants_page && page.is_none()) {
            match seen(connection.next_message().await?) {
                Seen::Ack(request_id) => acked |= request_id == id,
                Seen::Refused(Some(request_id), error) if request_id == id => {
                    return Ok(Answer::Refused(error));
                }
                Seen::Refused(..) | Seen::Other => {}
                Seen::Page(found) => page = Some(found),
            }
        }
        Ok(Answer::Done(page))
    };
    tokio::time::timeout(TIMEOUT, reading).await?
}

/// Like [`ask`], a refusal being an error.
async fn exchange(connection: &mut Connection, request: ClientMessage) -> Result<Option<Page>> {
    match ask(connection, request).await? {
        Answer::Done(page) => Ok(page),
        Answer::Refused(error) => bail!("request refused: {error:?}"),
    }
}

/// Search page before `before`, or its refusal.
pub(crate) async fn search_page(
    connection: &mut Connection,
    scope: SearchScope,
    text: &str,
    before: Option<MessageId>,
) -> Result<Answer> {
    let request = ClientMessage::SearchMessages {
        scope,
        query: SearchQuery::new(text)?,
        before,
    };
    ask(connection, request).await
}

/// Latest messages of a channel: time until the page, and the page.
pub(crate) async fn latest(
    connection: &mut Connection,
    channel_id: ChannelId,
) -> Result<(Duration, Page)> {
    let request = ClientMessage::FetchHistory {
        channel_id,
        anchor: HistoryAnchor::Latest,
    };
    let started = Instant::now();
    let page = exchange(connection, request)
        .await?
        .context("page missing")?;
    Ok((started.elapsed(), page))
}

/// Adds a reaction.
pub(crate) async fn react(
    connection: &mut Connection,
    message_id: MessageId,
    emoji: &str,
) -> Result<()> {
    let emoji = Emoji::new(emoji)?;
    exchange(connection, ClientMessage::AddReaction { message_id, emoji }).await?;
    Ok(())
}

/// Edits a message of the session.
pub(crate) async fn edit(
    connection: &mut Connection,
    message_id: MessageId,
    body: &str,
) -> Result<()> {
    let body = MessageBody::new(body)?;
    let edit = ClientMessage::EditMessage {
        message_id,
        body: Some(body),
        remove_attachments: disvoice_protocol::FileIds::default(),
    };
    exchange(connection, edit).await?;
    Ok(())
}

/// Deletes a message (admin).
pub(crate) async fn delete(connection: &mut Connection, message_id: MessageId) -> Result<()> {
    exchange(connection, ClientMessage::DeleteMessage { message_id }).await?;
    Ok(())
}

/// Search: time until the `ack` and the page, and number of results.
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
    Ok((started.elapsed(), found.map_or(0, |page| page.ids.len())))
}

/// Sending a message: time until the `ack` (message written, index
/// included, and broadcast).
pub(crate) async fn send(
    connection: &mut Connection,
    channel_id: ChannelId,
    body: &str,
) -> Result<Duration> {
    let request = ClientMessage::SendMessage {
        channel_id,
        content: disvoice_protocol::OutgoingContent::text(MessageBody::new(body)?),
        reply_to: None,
    };
    let started = Instant::now();
    exchange(connection, request).await?;
    Ok(started.elapsed())
}

/// Sessions used in turn, each at most once every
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

    /// Next session, after waiting for its turn.
    pub(crate) async fn take(&mut self) -> &mut Connection {
        self.take_indexed().await.1
    }

    /// Next session and its rank in `names`, after waiting
    /// for its turn.
    pub(crate) async fn take_indexed(&mut self) -> (usize, &mut Connection) {
        let index = self.next;
        self.next = (self.next + 1) % self.sessions.len();
        let (connection, last) = &mut self.sessions[index];
        tokio::time::sleep_until((*last + MIN_GAP).into()).await;
        *last = Instant::now();
        (index, connection)
    }

    /// Returns the sessions, to hand each to a task.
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
