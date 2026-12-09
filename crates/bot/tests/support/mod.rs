//! Banc d'essai du bot : un vrai serveur Disvoice, un admin humain (simple
//! connexion), le bot lancé avec un fournisseur donné, et des journaux
//! capturés. Chaque binaire de test n'en utilise qu'une partie.

#![allow(dead_code)]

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
    ChannelId, ChatMessage, ClientMessage, MessageBody, Nickname, PublicKey, ServerMessage,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

pub const WAIT: Duration = Duration::from_secs(15);
pub const BOT_NICKNAME: &str = "disvoice-bot";

/// Journaux de tous les tests de ce binaire.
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

/// Serveur, admin connecté et bot en marche.
pub struct Bench {
    _data: TempDir,
    _bot_dir: TempDir,
    pub server: RunningServer,
    pub admin: Connection,
    pub bot_channel: ChannelId,
    pub public_channel: ChannelId,
    pub admin_key: PublicKey,
    pub bot_key: PublicKey,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<anyhow::Result<()>>>,
}

/// Lieux de la configuration du serveur.
pub fn server_toml(admins: &[PublicKey], bot_audience: &str) -> String {
    let admins: Vec<String> = admins.iter().map(|key| format!("\"{key}\"")).collect();
    format!(
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\nadmins = [{}]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"bot\"\ntype = \"text\"\naudience = \"{bot_audience}\"\n\
         [[channels]]\nname = \"jeux\"\ntype = \"text\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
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

/// Connexion simple d'une identité neuve.
pub async fn connect_as(server: &RunningServer, identity: &Identity, nickname: &str) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    connect(&request(server, nickname), identity, &mut known)
        .await
        .unwrap()
}

impl Bench {
    /// Démarre le serveur (canal du bot réservé ou non), connecte l'admin
    /// « alice », puis lance le bot avec `provider`.
    pub async fn start<P: LlmProvider>(
        provider: P,
        bot_audience: &str,
        limits: Limits,
        api_key: Option<ApiKey>,
    ) -> Self {
        log_buffer();
        let admin_identity = Identity::generate().unwrap();
        let bot_identity = Identity::generate().unwrap();
        let admin_key = admin_identity.public_key();
        let bot_key = bot_identity.public_key();
        let data = tempfile::tempdir().unwrap();
        let config = Config::from_toml(&server_toml(&[admin_key, bot_key], bot_audience)).unwrap();
        let server = start(ServerOptions::new(config, data.path().to_path_buf()))
            .await
            .unwrap();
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
            stop: Some(stop),
            task: Some(task),
        }
    }

    /// L'admin écrit dans un canal.
    pub async fn say(&mut self, channel: ChannelId, text: &str) {
        let body = MessageBody::new(text).unwrap();
        self.admin
            .send(ClientMessage::SendMessage {
                channel_id: channel,
                body,
                reply_to: None,
            })
            .await
            .unwrap();
    }

    /// Prochain message (créé ou modifié) du bot dans son canal.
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

    /// Messages du bot jusqu'à un texte qui vérifie `done`.
    pub async fn bot_until(&mut self, done: impl Fn(&str) -> bool) -> Vec<(Change, ChatMessage)> {
        let mut seen = Vec::new();
        loop {
            let (change, message) = self.bot_message().await;
            let finished = done(message.body.as_str());
            seen.push((change, message));
            if finished {
                return seen;
            }
        }
    }

    /// Arrête le bot et le serveur ; le bot doit s'être arrêté proprement.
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

/// Création ou modification d'un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Created,
    Edited,
}

/// Lit les messages jusqu'à celui que `pick` reconnaît.
pub async fn wait_for<T>(
    connection: &mut Connection,
    mut pick: impl FnMut(&ServerMessage) -> Option<T>,
) -> T {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let message = tokio::time::timeout_at(deadline, connection.next_message())
            .await
            .expect("message attendu")
            .unwrap();
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

/// Codes de confirmation donnés dans un texte du bot, dans l'ordre.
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
