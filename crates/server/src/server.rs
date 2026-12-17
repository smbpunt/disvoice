//! Server startup and shutdown.

mod environment;
mod error;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{AdminToken, QuotaBytes, ServerPassword};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::announce::{self, Announced, SystemResolver};
use crate::auth::admin_token::AdminTokenStore;
use crate::auth::limiter::{AttemptLimiter, LimiterPolicy};
use crate::bootstrap::{BootstrapStore, seed};
use crate::cleanup::RetentionTask;
use crate::clock::{Clock, SystemClock};
use crate::config::{Config, NetworkConfig, PublicAudioAddress, diff};
use crate::files::{DiskBlobs, Files};
use crate::gifs::{DROP_FOLDER, DepositTask, RunningDeposit};
use crate::hub::{HubHandle, LayoutRevisions};
use crate::mirror::{self, BootContext, Booted, MirrorLink, MirrorPaths, MirrorTask};
use crate::moderation::MuteStore;
use crate::net::tls::TlsIdentity;
use crate::net::{Context, listener};
use crate::provisioning::{BACKUP_DIR, Stamp, apply_changes, read_state};
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::Database;
use crate::voice::{VoiceHandle, VoiceTask};
pub use error::StartError;

/// Name of the database file in the data folder.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Capacity of the queue of connection attempts.
const ATTEMPT_QUEUE: usize = 1024;

/// Default polling period of the mirror file.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Delay without progress after which a file transfer is cut.
pub const DEFAULT_TRANSFER_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Period of the retention passes (F258).
pub const DEFAULT_RETENTION_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Period of the sweeps of the GIF drop folder (F274).
pub const DEFAULT_GIF_DROP_INTERVAL: Duration = Duration::from_secs(30);

/// Where the configuration comes from.
#[derive(Debug, Clone)]
pub enum ConfigSource {
    /// Watched mirror file (F52): the file follows the state and the state
    /// follows the file, live. Absent on an empty database, the default
    /// file is written there.
    Mirror(PathBuf),
    /// Configuration fixed by the code (tests, integration), without a file:
    /// it creates an empty database, and its network is served at each start.
    Fixed(Config),
}

/// Startup parameters.
pub struct ServerOptions {
    /// Source of the configuration.
    pub config: ConfigSource,
    /// Data folder: SQLite database, TLS certificate, backups and
    /// last synchronized version of the file.
    pub data_dir: PathBuf,
    /// Clock (system in production, manual in tests).
    pub clock: Arc<dyn Clock>,
    /// Password of a new database (`DISVOICE_INITIAL_PASSWORD`, F78);
    /// ignored if the database already exists.
    pub initial_password: Option<ServerPassword>,
    /// Imposed public audio address (`DISVOICE_PUBLIC_AUDIO_ADDRESS`):
    /// takes precedence over that of the file, without being written to it.
    pub public_audio_address: Option<PublicAudioAddress>,
    /// Imposed total quota (`DISVOICE_TOTAL_QUOTA_MB`, F271): written in
    /// the settings at startup, over the file and the database; neither
    /// the protocol nor the file can change it then.
    pub total_quota: Option<QuotaBytes>,
    /// Polling period of the mirror file (short in tests).
    pub poll_interval: Duration,
    /// Delay without progress after which a file transfer is cut.
    pub transfer_idle_timeout: Duration,
    /// Period of the retention passes, the first one at startup (F258);
    /// zero: only the startup pass and those a setting change asks for.
    pub retention_interval: Duration,
    /// Period of the sweeps of `<data>/gifs/`, the first one at startup
    /// (F274); zero: only the startup sweep.
    pub gif_drop_interval: Duration,
}

impl ServerOptions {
    /// Options of a configuration fixed by the code, system clock.
    pub fn new(config: Config, data_dir: PathBuf) -> Self {
        Self::with_source(ConfigSource::Fixed(config), data_dir)
    }

    /// Options of a watched mirror file, system clock.
    pub fn mirrored(file: PathBuf, data_dir: PathBuf) -> Self {
        Self::with_source(ConfigSource::Mirror(file), data_dir)
    }

    fn with_source(config: ConfigSource, data_dir: PathBuf) -> Self {
        Self {
            config,
            data_dir,
            clock: Arc::new(SystemClock),
            initial_password: None,
            public_audio_address: None,
            total_quota: None,
            poll_interval: DEFAULT_POLL_INTERVAL,
            transfer_idle_timeout: DEFAULT_TRANSFER_IDLE_TIMEOUT,
            retention_interval: DEFAULT_RETENTION_INTERVAL,
            gif_drop_interval: DEFAULT_GIF_DROP_INTERVAL,
        }
    }
}

/// Started server.
pub struct RunningServer {
    local_addr: SocketAddr,
    fingerprint: String,
    admin_token: Option<AdminToken>,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
    voice: VoiceTask,
    mirror: Option<MirrorTask>,
    gif_drop: RunningDeposit,
}

impl RunningServer {
    /// Effective listening address of the WebSocket (useful with port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// SHA-256 fingerprint (hex) of the TLS certificate.
    pub fn certificate_fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Number of sweeps of the GIF drop folder done since startup (F274).
    pub fn gif_drop_sweeps(&self) -> u64 {
        self.gif_drop.sweeps()
    }

    /// Admin token still valid at startup, as displayed in the logs (F42).
    pub fn admin_token(&self) -> Option<AdminToken> {
        self.admin_token
    }

    /// Stops listening, disconnects the sessions (`server_shutdown`), stops
    /// the mirror and closes the audio port: on return, both ports are
    /// released and a new server can take them again.
    pub async fn shutdown(self) {
        // The listening loop may have stopped by itself.
        let _ = self.shutdown.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("listening loop stopped: {error}");
        }
        // Listening is over: the sweep stops between two files.
        self.gif_drop.stop().await;
        if let Some(mirror) = self.mirror {
            mirror.stop().await;
        }
        self.voice.stop().await;
    }
}

/// What startup prepares, outside any asynchronous task.
struct Prepared {
    database: Database,
    tls: TlsIdentity,
    blobs: DiskBlobs,
}

/// Blocking startup operations: folders, certificate, database.
fn prepare(data_dir: &Path) -> Result<Prepared, StartError> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::create_dir_all(data_dir.join(DROP_FOLDER))?;
    let tls = TlsIdentity::load_or_create(data_dir)?;
    let database = Database::open(&data_dir.join(DATABASE_FILE))?;
    let blobs = DiskBlobs::prepare(data_dir)?;
    Ok(Prepared {
        database,
        tls,
        blobs,
    })
}

/// Configuration fixed by the code: an empty database is created and the
/// configuration is applied to it like a file; an existing database is
/// kept as is.
async fn boot_fixed(
    database: &Database,
    config: &Config,
    options: &ServerOptions,
) -> Result<(), StartError> {
    if database.call(|store| store.is_initialized()).await?? {
        return Ok(());
    }
    let document = config.document().clone();
    let now = options.clock.now();
    let name = document.settings().name.clone();
    seed(database, name, options.initial_password.clone(), now).await?;
    let backups = options.data_dir.join(BACKUP_DIR);
    let stamp = Stamp { now, author: None };
    database
        .call(move |store| {
            let network = document.network();
            let empty = read_state(store, network)?;
            apply_changes(store, network, &diff(&empty, &document), stamp, &backups)
        })
        .await??;
    Ok(())
}

/// Admin token still valid, displayed in the logs (F42).
async fn pending_admin_token(database: &Database) -> Result<Option<AdminToken>, StartError> {
    let admin_token = database.call(|store| store.pending_admin_token()).await??;
    if let Some(token) = admin_token {
        tracing::warn!(
            "one-time admin token: {} — the first user to enter it becomes admin",
            token.to_hex()
        );
    }
    Ok(admin_token)
}

/// Opens the audio port and prepares the public address to announce.
async fn bind_audio(network: &NetworkConfig) -> Result<(UdpSocket, Announced), StartError> {
    let udp = UdpSocket::bind(SocketAddr::new(network.bind_address, network.audio_port)).await?;
    let audio = udp.local_addr()?;
    tracing::info!("audio UDP listening on {audio}");
    if network.should_warn_unannounced_audio() {
        tracing::warn!(
            "no public audio address: each client will receive the address through which it \
             reaches the server, which does not work in Docker or behind a NAT; \
             set DISVOICE_PUBLIC_AUDIO_ADDRESS (or public_audio_address in [network])"
        );
    }
    let public = network.public_audio_address.as_ref();
    let announced = announce::start(public, audio, SystemResolver).await;
    Ok((udp, announced))
}

/// Database and configuration ready: network to listen on, possible mirror.
async fn configure(
    database: &Database,
    options: &ServerOptions,
    revisions: &LayoutRevisions,
) -> Result<(NetworkConfig, Option<(MirrorPaths, Booted)>), StartError> {
    let (mut network, mirror) = match &options.config {
        ConfigSource::Fixed(config) => {
            boot_fixed(database, config, options).await?;
            (config.network().clone(), None)
        }
        ConfigSource::Mirror(file) => {
            let paths = MirrorPaths::new(file.clone(), &options.data_dir);
            let booted = mirror::boot(BootContext {
                database,
                paths: &paths,
                password: options.initial_password.clone(),
                clock: &options.clock,
                revisions,
            })
            .await?;
            (booted.network.clone(), Some((paths, booted)))
        }
    };
    if let Some(public) = &options.public_audio_address {
        network.public_audio_address = Some(public.clone());
    }
    Ok((network, mirror))
}

/// Mirror ready to run.
type PendingMirror = (MirrorPaths, Booted, mpsc::Receiver<()>);

/// Link through which sessions notify the mirror, if there is one.
fn link_mirror(mirror: Option<(MirrorPaths, Booted)>) -> (MirrorLink, Option<PendingMirror>) {
    match mirror {
        Some((paths, booted)) => {
            let (link, signals) = MirrorLink::channel();
            (link, Some((paths, booted, signals)))
        }
        None => (MirrorLink::Off, None),
    }
}

/// Starts the mirror of the configuration file, if there is one.
fn spawn_mirror(
    context: &Arc<Context>,
    mirror: Option<PendingMirror>,
    poll_interval: Duration,
) -> Option<MirrorTask> {
    mirror.map(|(paths, booted, signals)| {
        mirror::spawn(Arc::clone(context), paths, booted, signals, poll_interval)
    })
}

/// Opens the WebSocket port; also returns the effective address (port 0).
async fn bind_websocket(
    network: &NetworkConfig,
    fingerprint: &str,
) -> Result<(TcpListener, SocketAddr), StartError> {
    let address = SocketAddr::new(network.bind_address, network.websocket_port);
    let tcp = TcpListener::bind(address).await?;
    let local_addr = tcp.local_addr()?;
    tracing::info!(
        "TLS WebSocket listening on {local_addr}, certificate fingerprint {fingerprint}"
    );
    Ok((tcp, local_addr))
}

/// Bitrate ceiling of a screen share (F125), read from the database.
async fn share_cap(database: &Database) -> Result<disvoice_protocol::VideoBitrate, StartError> {
    let settings = database.call(|store| store.server_settings()).await??;
    Ok(settings.share_max_bitrate)
}

/// Starts the registry of the sessions and the voice relay, from the layout,
/// the muted users and the share ceiling read from the database.
async fn spawn_voice(
    database: &Database,
    udp: UdpSocket,
    announced: Announced,
) -> Result<(HubHandle, VoiceHandle, VoiceTask), StartError> {
    let layout = database.call(|store| store.layout()).await??;
    let muted = database.call(|store| store.muted_users()).await??;
    let share_cap = share_cap(database).await?;
    let hub = crate::hub::spawn(&layout);
    let muted = muted.into_iter().collect();
    let (voice, task) = crate::voice::spawn(udp, announced, hub.clone(), muted, share_cap)?;
    Ok((hub, voice, task))
}

/// Starts the listening loop; returns its shutdown signal and its task.
fn spawn_listener(
    tcp: TcpListener,
    context: Arc<Context>,
    attempt_queue: mpsc::Receiver<crate::net::AttemptEvent>,
    retention: RetentionTask,
) -> (oneshot::Sender<()>, JoinHandle<()>) {
    let (shutdown, shutdown_signal) = oneshot::channel();
    let task = tokio::spawn(listener::run(
        tcp,
        context,
        AttemptLimiter::new(LimiterPolicy::DEFAULT),
        attempt_queue,
        retention,
        shutdown_signal,
    ));
    (shutdown, task)
}

/// Starts the server: prepares data and certificate, prepares the database and
/// the configuration file, then listens.
pub async fn start(options: ServerOptions) -> Result<RunningServer, StartError> {
    let prepared = {
        let data_dir = options.data_dir.clone();
        tokio::task::spawn_blocking(move || prepare(&data_dir)).await??
    };
    let revisions = LayoutRevisions::default();
    let (network, mirror) = configure(&prepared.database, &options, &revisions).await?;
    let quota = environment::impose_total_quota(&prepared.database, options.total_quota).await?;
    let admin_token = pending_admin_token(&prepared.database).await?;
    crate::files::start(&prepared.database, &prepared.blobs).await?;
    let fingerprint = prepared.tls.fingerprint();
    let (tcp, local_addr) = bind_websocket(&network, &fingerprint).await?;
    let (udp, announced) = bind_audio(&network).await?;
    let (hub, voice, voice_task) = spawn_voice(&prepared.database, udp, announced).await?;
    let (attempts, attempt_queue) = mpsc::channel(ATTEMPT_QUEUE);
    let (trigger, retention) = RetentionTask::new(options.retention_interval);
    let (link, mirror) = link_mirror(mirror);
    quota.notify(&link);
    let context = Arc::new(Context {
        hub,
        voice,
        layout_revisions: revisions,
        mute_revisions: crate::voice::MuteRevisions::default(),
        tls: prepared.tls.acceptor()?,
        gifs: crate::gifs::Library::new(prepared.database.clone()),
        database: prepared.database,
        data_dir: options.data_dir.clone(),
        network,
        clock: options.clock,
        attempts,
        mirror: link,
        files: Files::new(prepared.blobs, options.transfer_idle_timeout),
        retention: trigger,
        total_quota: quota.total,
    });
    let mirror = spawn_mirror(&context, mirror, options.poll_interval);
    let drop_folder = options.data_dir.join(DROP_FOLDER);
    let gif_drop =
        DepositTask::new(drop_folder, options.gif_drop_interval).spawn(Arc::clone(&context));
    let (shutdown, task) = spawn_listener(tcp, context, attempt_queue, retention);
    Ok(RunningServer {
        local_addr,
        fingerprint,
        admin_token,
        shutdown,
        task,
        voice: voice_task,
        mirror,
        gif_drop,
    })
}
