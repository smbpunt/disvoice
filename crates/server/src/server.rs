//! Server startup and shutdown.

mod environment;
mod error;
mod options;
#[cfg(test)]
mod races;
mod tasks;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::{AdminToken, Timestamp};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::announce::{self, Announced, OwnAddresses, SystemResolver};
use crate::auth::admin_token::AdminTokenStore;
use crate::bootstrap::{BootstrapStore, seed};
use crate::cleanup::RetentionTask;
use crate::clock::Clock;
use crate::config::{Config, NetworkConfig, diff};
use crate::files::{DiskBlobs, Files, UploadCuts, erase_freed};
use crate::gifs::{DROP_FOLDER, RunningDeposit};
use crate::hub::HubHandle;
use crate::link_preview::{Loader, Previews};
use crate::members::last_seen::LastSeenTask;
use crate::mirror::{self, BootContext, Booted, MirrorPaths, MirrorTask};
use crate::moderation::MuteStore;
use crate::music::Music;
use crate::net::Context;
use crate::net::listener::{self, Limiters};
use crate::net::tls::TlsIdentity;
use crate::playback::{self, Launches, PlaybackHandle, Youtube};
use crate::provisioning::{BACKUP_DIR, Stamp, apply_changes, read_state};
use crate::server_info::SettingsStore;
use crate::storage::Database;
use crate::voice::{MusicSetup, VoiceHandle, VoiceTask};
pub use error::StartError;
pub use options::{ConfigSource, DEFAULT_POLL_INTERVAL, ServerOptions};
use tasks::{link_mirror, spawn_gif_drop, spawn_mirror};

/// Name of the database file in the data folder.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Capacity of the queue of connection attempts.
const ATTEMPT_QUEUE: usize = 1024;

/// Started server.
pub struct RunningServer {
    local_addr: SocketAddr,
    fingerprint: String,
    admin_token: Option<AdminToken>,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
    hub: HubHandle,
    last_seen: LastSeenTask,
    voice: VoiceTask,
    database: Database,
    mirror: Option<MirrorTask>,
    gif_drop: RunningDeposit,
    previews: JoinHandle<()>,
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

    /// Number of first frames of GIFs of the drop folder decoded since
    /// startup, failed ones included (F274).
    pub fn gif_drop_decodings(&self) -> u64 {
        self.gif_drop.decodings()
    }

    /// Admin token still valid at startup, as displayed in the logs (F42).
    pub fn admin_token(&self) -> Option<AdminToken> {
        self.admin_token
    }

    /// Stops listening, disconnects the sessions (`server_shutdown`), stops
    /// the mirror and closes the audio port and the database: on return, both
    /// ports are released, a new server can take them again, and the database
    /// file no longer moves. The sessions still ending are not waited for, but
    /// the date of their departure is written (F586).
    pub async fn shutdown(self) {
        // The listening loop may have stopped by itself.
        let _ = self.shutdown.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("listening loop stopped: {error}");
            // It did not shut the registry down.
            let _ = self.hub.shutdown().await;
        }
        // The loads of previews are cut, without waiting for them (F421).
        self.previews.abort();
        // Listening is over: the sweep stops between two files.
        self.gif_drop.stop().await;
        if let Some(mirror) = self.mirror {
            mirror.stop().await;
        }
        self.voice.stop().await;
        self.last_seen.finish().await;
        // Last: the sessions still ending hold copies of `Database`, which
        // would keep it open.
        self.database.close().await;
    }
}

/// What startup prepares, outside any asynchronous task.
struct Prepared {
    database: Database,
    tls: TlsIdentity,
    blobs: DiskBlobs,
}

/// Blocking startup operations: database, folders, certificate. The version of
/// the configuration file comes first, then the database: nothing is written
/// beside one that is refused (F630).
fn prepare(data_dir: &Path, config: &ConfigSource, now: Timestamp) -> Result<Prepared, StartError> {
    if let ConfigSource::Mirror(file) = config {
        mirror::refuse_newer(file)?;
    }
    std::fs::create_dir_all(data_dir)?;
    let database = Database::open(&data_dir.join(DATABASE_FILE), now)?;
    std::fs::create_dir_all(data_dir.join(DROP_FOLDER))?;
    let tls = TlsIdentity::load_or_create(data_dir)?;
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

/// Starts the registry of the sessions, and what notes when each member was
/// last seen and tells the admins.
fn spawn_hub(database: &Database, clock: &Arc<dyn Clock>) -> (HubHandle, LastSeenTask) {
    let (hub, sightings) = crate::hub::spawn(Arc::clone(clock));
    let last_seen = LastSeenTask::spawn(database.clone(), hub.clone(), sightings);
    (hub, last_seen)
}

/// Hands the rights stored now, then after each change, to those who apply
/// them, in this order: the registry filters first, so that whoever leaves the
/// voice after it is told only to those who still see the channel. Then the
/// uploads no longer allowed are cut (F607). Before anyone connects: nobody has
/// a right until then.
async fn publish_rights(context: &Arc<Context>) -> Result<(), StartError> {
    let followers = vec![
        context.hub.rights_follower(),
        context.voice.rights_follower(),
        context.playback.rights_follower(),
    ];
    let (cuts, freed) = UploadCuts::new(context.files.transfers.clone());
    erase_freed(context, freed);
    let publishing = context.database.publish_rights_to(followers, cuts);
    Ok(publishing.await?)
}

/// Starts the voice relay, from the muted users and the limits of the videos
/// read from the database.
async fn spawn_voice(
    database: &Database,
    hub: &HubHandle,
    udp: UdpSocket,
    announced: Announced,
    (playback, music): (PlaybackHandle, MusicSetup),
) -> Result<(VoiceHandle, VoiceTask), StartError> {
    let muted = database.call(|store| store.muted_users()).await??;
    let settings = database.call(|store| store.server_settings()).await??;
    let muted = muted.into_iter().collect();
    let relay = crate::voice::spawn(
        udp,
        announced,
        (hub.clone(), playback),
        music,
        muted,
        settings.video,
    )?;
    Ok(relay)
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
        Limiters::default(),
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
        let (data_dir, config) = (options.data_dir.clone(), options.config.clone());
        let now = options.clock.now();
        tokio::task::spawn_blocking(move || prepare(&data_dir, &config, now)).await??
    };
    let (network, mirror) = configure(&prepared.database, &options).await?;
    let quota = environment::impose_total_quota(&prepared.database, options.total_quota).await?;
    let admin_token = pending_admin_token(&prepared.database).await?;
    crate::files::start(&prepared.database, &prepared.blobs).await?;
    let fingerprint = prepared.tls.fingerprint();
    let (tcp, local_addr) = bind_websocket(&network, &fingerprint).await?;
    let (udp, announced) = bind_audio(&network).await?;
    let own = OwnAddresses::new(announced.clone(), [network.bind_address, local_addr.ip()]);
    let youtube = Youtube::new(options.outbound.clone(), own.clone());
    let loader = Loader::new(options.outbound.clone(), prepared.blobs.clone(), own);
    let (playback, playback_inbox) = PlaybackHandle::channel();
    let timer = options.playback_timer;
    let (music, inbox) = Music::new(prepared.tls.digest(), Arc::clone(&timer));
    let sound = MusicSetup {
        inbox,
        timer: Arc::clone(&timer),
    };
    let played = (playback.clone(), sound);
    let (hub, last_seen) = spawn_hub(&prepared.database, &options.clock);
    let (voice, voice_task) = spawn_voice(&prepared.database, &hub, udp, announced, played).await?;
    let (previews, demands) = Previews::channel();
    let (launches, videos) = Launches::channel();
    let (attempts, attempt_queue) = mpsc::channel(ATTEMPT_QUEUE);
    let (trigger, retention) = RetentionTask::new(options.retention_interval);
    let (link, mirror) = link_mirror(mirror);
    quota.notify(&link);
    let context = Arc::new(Context {
        hub,
        voice,
        playback,
        launches,
        music,
        mute_revisions: crate::voice::MuteRevisions::default(),
        announcements: crate::announcements::Announcements::default(),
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
        previews,
    });
    playback::spawn(&context, playback_inbox, Arc::clone(&timer));
    publish_rights(&context).await?;
    playback::spawn_launches(&context, videos, (youtube, timer));
    let previews = crate::link_preview::spawn(Arc::clone(&context), demands, loader);
    let mirror = spawn_mirror(&context, mirror, options.poll_interval);
    let (hub, database) = (context.hub.clone(), context.database.clone());
    let gif_drop = spawn_gif_drop(&context, &options.data_dir, options.gif_drop_interval);
    let (shutdown, task) = spawn_listener(tcp, context, attempt_queue, retention);
    Ok(RunningServer {
        local_addr,
        fingerprint,
        admin_token,
        shutdown,
        task,
        hub,
        last_seen,
        voice: voice_task,
        database,
        mirror,
        gif_drop,
        previews,
    })
}
