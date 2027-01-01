//! Real races against the rights (T265): the database thread is held just
//! before it writes a change of the rights, requests of connected clients
//! arrive behind it, then it goes on. No delay proves anything: each request
//! is known to wait before the change is written.

mod agreed;
mod closed;
mod demoted;
mod lists;
mod ranks;
mod reading;
mod together;
mod visitors;

use std::sync::{Arc, mpsc};
use std::time::Duration;

use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, MessageBody, MessageId, Nickname, PublicKey, RequestId,
    ServerMessage, UserId,
};
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::{RunningServer, ServerOptions, start};
use crate::channel_settings::fixtures::OPEN_DEFAULTS;
use crate::clock::{Clock, SystemClock};
use crate::config::Config;
use crate::storage::{Database, SqliteStore};

/// Longest wait for what must happen; reached only by a failure.
const PATIENCE: Duration = Duration::from_secs(20);

/// Someone, before they connect.
struct Person {
    folder: TempDir,
    identity: Identity,
    nickname: &'static str,
}

impl Person {
    fn new(nickname: &'static str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (identity, _) = Identity::load_or_create(folder.path()).unwrap();
        Self {
            folder,
            identity,
            nickname,
        }
    }

    fn key(&self) -> PublicKey {
        self.identity.public_key()
    }

    async fn enter(&self, server: &RunningServer) -> Connection {
        let address = server.local_addr();
        let request = ConnectRequest {
            address: ServerAddress::new(&address.ip().to_string(), address.port()).unwrap(),
            nickname: Nickname::new(self.nickname).unwrap(),
            password: None,
        };
        let mut known = KnownServers::load(self.folder.path()).unwrap();
        connect(&request, &self.identity, &mut known).await.unwrap()
    }
}

/// A server with a text channel, then a voice one, and these admins.
struct World {
    _data: TempDir,
    server: RunningServer,
}

impl World {
    async fn new(admins: &[&Person]) -> Self {
        Self::at(admins, Arc::new(SystemClock)).await
    }

    /// The same, at the time of this clock.
    async fn at(admins: &[&Person], clock: Arc<dyn Clock>) -> Self {
        let data = tempfile::tempdir().unwrap();
        // The server gives the identifiers, in this order.
        let text = configuration(admins, "\"Tout le monde\"");
        let text = text.replace("id = 1\n", "").replace("id = 2\n", "");
        // A visitor knows nobody, as on a new server.
        let everyone = "color = \"white\"\nrights = [\"see_members\"]";
        assert_eq!(text.matches(everyone).count(), 1);
        let text = text.replace(everyone, "color = \"white\"\nrights = []");
        let config = Config::from_toml(&text).unwrap();
        let options = ServerOptions {
            clock,
            ..ServerOptions::new(config, data.path().to_path_buf())
        };
        let server = start(options).await.unwrap();
        Self {
            _data: data,
            server,
        }
    }

    /// Holds the database thread just before `write`. On return it is held.
    async fn hold<R: Send + 'static>(
        &self,
        write: impl FnOnce(&mut SqliteStore) -> R + Send + 'static,
    ) -> Held<R> {
        let database = self.server.database.clone();
        let (release, released) = mpsc::channel::<()>();
        let (reached, held) = oneshot::channel();
        let (thread, asked) = (database.clone(), database.clone());
        let write = tokio::spawn(async move {
            let job = move |store: &mut SqliteStore| {
                let _ = reached.send(());
                released.recv().unwrap();
                write(store)
            };
            thread.call(job).await.unwrap()
        });
        held.await.unwrap();
        Held {
            before: asked.asked(),
            database,
            release,
            write,
        }
    }
}

/// The database thread, held before a write.
struct Held<R> {
    database: Database,
    /// Functions asked when it was held.
    before: u64,
    release: mpsc::Sender<()>,
    write: JoinHandle<R>,
}

impl<R> Held<R> {
    /// Waits until `count` requests are behind the write.
    async fn reached(&self, count: u64) {
        let arrived = async {
            // The thread is held: what is asked stays behind the write.
            while self.database.asked() < self.before + count {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(PATIENCE, arrived).await.unwrap();
    }

    /// Same, then lets it go on; what it returned.
    async fn release_after(self, count: u64) -> R {
        self.reached(count).await;
        self.release.send(()).unwrap();
        self.write.await.unwrap()
    }
}

/// Configuration with a text channel, `chat`, and a voice one, `voice`, seen
/// by these roles, shares included.
fn configuration(admins: &[&Person], view: &str) -> String {
    let admins = admins.iter().map(|p| format!("\"{}\"", p.key().to_hex()));
    let admins = admins.collect::<Vec<_>>().join(", ");
    format!(
        "config_version = 3\nname = \"Test\"\nmax_users = 50\n\
         admins = [{admins}]\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}\
         [[channels]]\nid = 1\nname = \"chat\"\ntype = \"text\"\nhistory = \"full\"\n\
         [[channels]]\nid = 2\nname = \"voice\"\ntype = \"voice\"\nview = [{view}]\n"
    )
}

const CHAT: u64 = 1;
const VOICE: u64 = 2;

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn me(connection: &Connection) -> UserId {
    connection.welcome().user_id
}

/// Next message that satisfies `wanted`; the others are ignored.
async fn hear(
    connection: &mut Connection,
    wanted: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    let hearing = async {
        loop {
            let message = connection.next_message().await.unwrap();
            if wanted(&message) {
                return message;
            }
        }
    };
    tokio::time::timeout(PATIENCE, hearing).await.unwrap()
}

/// Answer to this request.
async fn answer(connection: &mut Connection, request: RequestId) -> Result<(), ErrorCode> {
    let answers = |message: &ServerMessage| match message {
        ServerMessage::Ack { request_id } => *request_id == request,
        ServerMessage::Error { request_id, .. } => *request_id == Some(request),
        _ => false,
    };
    match hear(connection, answers).await {
        ServerMessage::Error { error, .. } => Err(error),
        _ => Ok(()),
    }
}

/// Sends a request and waits for its answer.
async fn ask(connection: &mut Connection, message: ClientMessage) -> Result<(), ErrorCode> {
    let request = connection.send(message).await.unwrap();
    answer(connection, request).await
}

/// Says something in the text channel; its identifier.
async fn say(connection: &mut Connection, text: &str) -> MessageId {
    let body = MessageBody::new(text).unwrap();
    connection.send_message(channel(CHAT), body).await.unwrap();
    let author = me(connection);
    let mine = |m: &ServerMessage| matches!(m, ServerMessage::MessageCreated { message } if message.author_id == author);
    match hear(connection, mine).await {
        ServerMessage::MessageCreated { message } => message.id,
        other => unreachable!("{other:?}"),
    }
}
