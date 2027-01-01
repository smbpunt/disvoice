//! Bot test bench: a real Disvoice server, a human admin (plain
//! connection), the bot started with a given provider, and captured logs.
//! Each test binary uses only part of it.

#![allow(dead_code)]

#[path = "../../../server/tests/common/open.rs"]
mod open_server;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use disvoice_bot::config::{ApiKey, ConfirmationDelay, ContextLimits, Limits, RequestsPerMinute};
use disvoice_bot::llm::LlmProvider;
use disvoice_bot::{BotSetup, run};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, FileRequest, MessageBody, Nickname, PublicKey,
    ServerMessage,
};
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions};
use open_server::start;
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

pub const WAIT: Duration = Duration::from_secs(15);
pub const BOT_NICKNAME: &str = "disvoice-bot";

/// Logs of all tests of this binary.
pub fn logs() -> String {
    let buffer = log_buffer();
    let bytes = buffer.lock().unwrap_or_else(PoisonError::into_inner);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn log_buffer() -> Arc<Mutex<Vec<u8>>> {
    static BUFFER: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();
    BUFFER
        .get_or_init(|| {
            let buffer = Arc::new(Mutex::new(Vec::new()));
            let writer = Arc::clone(&buffer);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(move || Capture(Arc::clone(&writer)))
                .try_init();
            buffer
        })
        .clone()
}

struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub fn limits(per_minute: u32, confirmation: Duration) -> Limits {
    Limits {
        requests_per_minute: RequestsPerMinute::new(per_minute).unwrap(),
        context: ContextLimits::new(40, 24_000).unwrap(),
        confirmation: ConfirmationDelay::new(confirmation).unwrap(),
    }
}

/// Server, connected admin and running bot.
pub struct Bench {
    _data: TempDir,
    _bot_dir: TempDir,
    pub server: RunningServer,
    pub admin: Connection,
    pub bot_channel: ChannelId,
    pub public_channel: ChannelId,
    pub admin_key: PublicKey,
    pub bot_key: PublicKey,
    admin_identity: Identity,
    bot_view: String,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<anyhow::Result<()>>>,
}

/// Server configuration text.
pub fn server_toml(admins: &[PublicKey], bot_view: &str) -> String {
    let admins: Vec<String> = admins.iter().map(|key| format!("\"{key}\"")).collect();
    format!(
        "name = \"Test\"\nmax_users = 10\nadmins = [{}]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"bot\"\ntype = \"text\"\nview = {bot_view}\n\
         [[channels]]\nname = \"jeux\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        admins.join(", ")
    )
}

pub fn request(server: &RunningServer, nickname: &str) -> ConnectRequest {
    let addr = server.local_addr();
    ConnectRequest {
        address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    }
}

/// Plain connection of a new identity.
pub async fn connect_as(server: &RunningServer, identity: &Identity, nickname: &str) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    connect(&request(server, nickname), identity, &mut known)
        .await
        .unwrap()
}

impl Bench {
    /// Starts the server (bot channel reserved or not), connects the admin
    /// "alice", then starts the bot with `provider`.
    pub async fn start<P: LlmProvider>(
        provider: P,
        bot_view: &str,
        limits: Limits,
        api_key: Option<ApiKey>,
    ) -> Self {
        Self::start_clocked(provider, bot_view, limits, api_key, None).await
    }

    /// Same, the server on `clock` when given.
    pub async fn start_clocked<P: LlmProvider>(
        provider: P,
        bot_view: &str,
        limits: Limits,
        api_key: Option<ApiKey>,
        clock: Option<Arc<ManualClock>>,
    ) -> Self {
        let set = |options: &mut ServerOptions| {
            if let Some(clock) = clock {
                options.clock = clock;
            }
        };
        Self::start_set(provider, (bot_view, limits, api_key), set).await
    }

    /// Same, the options of the server changed by `set`.
    pub async fn start_set<P: LlmProvider>(
        provider: P,
        (bot_view, limits, api_key): (&str, Limits, Option<ApiKey>),
        set: impl FnOnce(&mut ServerOptions),
    ) -> Self {
        log_buffer();
        let admin_identity = Identity::generate().unwrap();
        let bot_identity = Identity::generate().unwrap();
        let admin_key = admin_identity.public_key();
        let bot_key = bot_identity.public_key();
        let data = tempfile::tempdir().unwrap();
        let config = Config::from_toml(&server_toml(&[admin_key, bot_key], bot_view)).unwrap();
        let mut options = ServerOptions::new(config, data.path().to_path_buf());
        set(&mut options);
        let server = start(options).await.unwrap();
        let mut admin = connect_as(&server, &admin_identity, "alice").await;
        let channel = |name: &str| {
            admin
                .welcome()
                .server
                .channels
                .iter()
                .find(|channel| channel.name.as_str() == name)
                .unwrap()
                .id
        };
        let (bot_channel, public_channel) = (channel("bot"), channel("accueil"));
        let bot_dir = tempfile::tempdir().unwrap();
        let setup = BotSetup {
            identity: bot_identity,
            known: KnownServers::load(bot_dir.path()).unwrap(),
            request: request(&server, BOT_NICKNAME),
            channel: bot_channel,
            limits,
            api_key,
        };
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(run(setup, provider, async {
            let _ = stopped.await;
        }));
        wait_for(&mut admin, |message| match message {
            ServerMessage::UserConnected { user } if user.nickname.as_str() == BOT_NICKNAME => {
                Some(())
            }
            _ => None,
        })
        .await;
        Self {
            _data: data,
            _bot_dir: bot_dir,
            server,
            admin,
            bot_channel,
            public_channel,
            admin_key,
            bot_key,
            admin_identity,
            bot_view: bot_view.to_owned(),
            stop: Some(stop),
            task: Some(task),
        }
    }

    /// Stops the server and starts it again on the same port and data:
    /// every session is cut. The admin reconnects, and the bot is back
    /// when this returns.
    pub async fn restart(self) -> Self {
        let Bench {
            _data,
            _bot_dir,
            server,
            admin,
            bot_channel,
            public_channel,
            admin_key,
            bot_key,
            admin_identity,
            bot_view,
            stop,
            task,
        } = self;
        let port = server.local_addr().port();
        drop(admin);
        server.shutdown().await;
        let toml = server_toml(&[admin_key, bot_key], &bot_view)
            .replace("websocket_port = 0", &format!("websocket_port = {port}"));
        let config = Config::from_toml(&toml).unwrap();
        let server = start(ServerOptions::new(config, _data.path().to_path_buf()))
            .await
            .unwrap();
        let mut admin = connect_as(&server, &admin_identity, "alice").await;
        let back = |connection: &Connection| {
            let users = &connection.welcome().server.users;
            users
                .iter()
                .any(|user| user.nickname.as_str() == BOT_NICKNAME)
        };
        if !back(&admin) {
            wait_for(&mut admin, |message| match message {
                ServerMessage::UserConnected { user } if user.nickname.as_str() == BOT_NICKNAME => {
                    Some(())
                }
                _ => None,
            })
            .await;
        }
        Self {
            _data,
            _bot_dir,
            server,
            admin,
            bot_channel,
            public_channel,
            admin_key,
            bot_key,
            admin_identity,
            bot_view,
            stop,
            task,
        }
    }

    /// The admin writes in a channel.
    pub async fn say(&mut self, channel: ChannelId, text: &str) {
        let body = MessageBody::new(text).unwrap();
        self.admin
            .send(ClientMessage::SendMessage {
                channel_id: channel,
                content: disvoice_protocol::OutgoingContent::text(body),
                reply_to: None,
            })
            .await
            .unwrap();
    }

    /// Next message (created or edited) of the bot in its channel.
    pub async fn bot_message(&mut self) -> (Change, ChatMessage) {
        let channel = self.bot_channel;
        wait_for(&mut self.admin, |message| {
            let (change, message) = match message {
                ServerMessage::MessageCreated { message } => (Change::Created, message),
                ServerMessage::MessageEdited { message } => (Change::Edited, message),
                _ => return None,
            };
            (message.channel_id == channel && message.author_nickname.as_str() == BOT_NICKNAME)
                .then(|| (change, message.clone()))
        })
        .await
    }

    /// Bot messages up to a text that satisfies `done`.
    pub async fn bot_until(&mut self, done: impl Fn(&str) -> bool) -> Vec<(Change, ChatMessage)> {
        let mut seen = Vec::new();
        loop {
            let (change, message) = self.bot_message().await;
            let finished = done(message.content.as_text().unwrap().body_text());
            seen.push((change, message));
            if finished {
                return seen;
            }
        }
    }

    /// Stops the bot and the server; the bot must have stopped cleanly.
    pub async fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let result = tokio::time::timeout(WAIT, task).await.unwrap().unwrap();
            assert!(result.is_ok(), "{result:?}");
        }
        self.server.shutdown().await;
    }
}

/// Creation or edit of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Created,
    Edited,
}

/// Reads messages up to the one `pick` recognises.
pub async fn wait_for<T>(
    connection: &mut Connection,
    mut pick: impl FnMut(&ServerMessage) -> Option<T>,
) -> T {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let message = tokio::time::timeout_at(deadline, connection.next_message())
            .await
            .expect("message expected")
            .unwrap();
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

/// Confirmation codes given in a bot text, in order.
pub fn codes_in(text: &str) -> Vec<String> {
    text.split("confirmer ")
        .skip(1)
        .filter_map(|after| after.split_whitespace().next())
        .filter(|word| {
            word.len() == disvoice_bot::confirm::CODE_LENGTH
                && word
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
        .map(str::to_owned)
        .collect()
}

/// Messages of `channel`, read in the storage view by the human admin.
pub async fn messages_in(bench: &mut Bench, channel: ChannelId) -> u64 {
    let fetch = ClientMessage::Files(FileRequest::FetchStorage);
    bench.admin.send(fetch).await.unwrap();
    wait_for(&mut bench.admin, |message| {
        let ServerMessage::Storage(report) = message else {
            return None;
        };
        let found = report.channels.iter().find(|row| row.channel_id == channel);
        Some(found.map_or(0, |row| row.messages))
    })
    .await
}
