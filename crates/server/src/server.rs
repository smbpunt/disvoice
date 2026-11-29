//! Démarrage et arrêt du serveur.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{AdminToken, ServerPassword};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::auth::admin_token::AdminTokenStore;
use crate::auth::limiter::{AttemptLimiter, LimiterPolicy};
use crate::auth::password::PasswordError;
use crate::bootstrap::{BootstrapStore, seed};
use crate::clock::{Clock, SystemClock};
use crate::config::{Config, NetworkConfig, PublicAudioAddress, diff};
use crate::hub::LayoutRevisions;
use crate::mirror::{self, BootContext, Booted, MirrorLink, MirrorPaths, MirrorTask};
use crate::moderation::MuteStore;
use crate::net::tls::{TlsError, TlsIdentity};
use crate::net::{Context, listener};
use crate::provisioning::{BACKUP_DIR, ProvisioningError, Stamp, apply_changes, read_state};
use crate::random::RandomError;
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::{Database, StoreError};
use crate::voice::VoiceTask;

/// Nom du fichier de base dans le dossier de données.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Capacité de la file des tentatives de connexion.
const ATTEMPT_QUEUE: usize = 1024;

/// Période de scrutation du fichier miroir par défaut.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Erreur au démarrage.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// Dossier de données ou écoute réseau.
    #[error("entrée/sortie : {0}")]
    Io(#[from] std::io::Error),
    /// Certificat TLS.
    #[error(transparent)]
    Tls(#[from] TlsError),
    /// Base de données.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Générateur aléatoire.
    #[error(transparent)]
    Random(#[from] RandomError),
    /// Hachage du mot de passe.
    #[error("{0}")]
    Password(String),
    /// Configuration refusée (fichier invalide, ancien format sur une base
    /// vide…), avec la raison.
    #[error("{0}")]
    Config(String),
    /// Tâche de préparation interrompue.
    #[error("préparation interrompue : {0}")]
    Join(#[from] tokio::task::JoinError),
}

impl From<PasswordError> for StartError {
    fn from(error: PasswordError) -> Self {
        StartError::Password(error.to_string())
    }
}

impl From<ProvisioningError> for StartError {
    fn from(error: ProvisioningError) -> Self {
        StartError::Config(error.to_string())
    }
}

/// D'où vient la configuration.
#[derive(Debug, Clone)]
pub enum ConfigSource {
    /// Fichier miroir surveillé (F52) : le fichier suit l'état et l'état
    /// suit le fichier, à chaud. Absent sur une base vide, le fichier par
    /// défaut y est écrit.
    Mirror(PathBuf),
    /// Configuration fixée par le code (tests, intégration), sans fichier :
    /// elle crée une base vide, et son réseau sert à chaque démarrage.
    Fixed(Config),
}

/// Paramètres de démarrage.
pub struct ServerOptions {
    /// Source de la configuration.
    pub config: ConfigSource,
    /// Dossier de données : base SQLite, certificat TLS, sauvegardes et
    /// dernière version synchronisée du fichier.
    pub data_dir: PathBuf,
    /// Horloge (système en production, manuelle en test).
    pub clock: Arc<dyn Clock>,
    /// Mot de passe d'une base neuve (`DISVOICE_INITIAL_PASSWORD`, F78) ;
    /// ignoré si la base existe déjà.
    pub initial_password: Option<ServerPassword>,
    /// Adresse audio publique imposée (`DISVOICE_PUBLIC_AUDIO_ADDRESS`) :
    /// l'emporte sur celle du fichier, sans y être écrite.
    pub public_audio_address: Option<PublicAudioAddress>,
    /// Période de scrutation du fichier miroir (courte en test).
    pub poll_interval: Duration,
}

impl ServerOptions {
    /// Options d'une configuration fixée par le code, horloge système.
    pub fn new(config: Config, data_dir: PathBuf) -> Self {
        Self::with_source(ConfigSource::Fixed(config), data_dir)
    }

    /// Options d'un fichier miroir surveillé, horloge système.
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
            poll_interval: DEFAULT_POLL_INTERVAL,
        }
    }
}

/// Serveur démarré.
pub struct RunningServer {
    local_addr: SocketAddr,
    fingerprint: String,
    admin_token: Option<AdminToken>,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
    voice: VoiceTask,
    mirror: Option<MirrorTask>,
}

impl RunningServer {
    /// Adresse d'écoute effective du WebSocket (utile avec le port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Empreinte SHA-256 (hex) du certificat TLS.
    pub fn certificate_fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Jeton admin encore valide au démarrage, tel qu'affiché dans les logs (F42).
    pub fn admin_token(&self) -> Option<AdminToken> {
        self.admin_token
    }

    /// Arrête l'écoute, déconnecte les sessions (`server_shutdown`), arrête
    /// le miroir et ferme le port audio : au retour, les deux ports sont
    /// libérés et un nouveau serveur peut les reprendre.
    pub async fn shutdown(self) {
        // La boucle d'écoute a pu s'arrêter d'elle-même.
        let _ = self.shutdown.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt de la boucle d'écoute : {error}");
        }
        if let Some(mirror) = self.mirror {
            mirror.stop().await;
        }
        self.voice.stop().await;
    }
}

/// Ce que prépare le démarrage, hors de toute tâche asynchrone.
struct Prepared {
    database: Database,
    tls: TlsIdentity,
}

/// Opérations bloquantes du démarrage : dossier, certificat, base.
fn prepare(data_dir: &Path) -> Result<Prepared, StartError> {
    std::fs::create_dir_all(data_dir)?;
    let tls = TlsIdentity::load_or_create(data_dir)?;
    let database = Database::open(&data_dir.join(DATABASE_FILE))?;
    Ok(Prepared { database, tls })
}

/// Configuration fixée par le code : une base vide est créée et la
/// configuration y est appliquée comme un fichier ; une base existante est
/// gardée telle quelle.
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

/// Jeton admin encore valide, affiché dans les logs (F42).
async fn pending_admin_token(database: &Database) -> Result<Option<AdminToken>, StartError> {
    let admin_token = database.call(|store| store.pending_admin_token()).await??;
    if let Some(token) = admin_token {
        tracing::warn!(
            "jeton admin à usage unique : {} — le premier utilisateur qui le saisit devient admin",
            token.to_hex()
        );
    }
    Ok(admin_token)
}

/// Ouvre le port audio ; rend aussi l'adresse publique à annoncer, s'il y
/// en a une.
async fn bind_audio(
    network: &NetworkConfig,
) -> Result<(UdpSocket, Option<SocketAddr>), StartError> {
    let udp = UdpSocket::bind(SocketAddr::new(network.bind_address, network.audio_port)).await?;
    let audio = udp.local_addr()?;
    let announced = network.announced_audio_address(audio.port());
    match announced {
        Some(public) => tracing::info!("écoute audio UDP sur {audio}, adresse annoncée {public}"),
        None => tracing::info!("écoute audio UDP sur {audio}"),
    }
    if network.should_warn_unannounced_audio() {
        tracing::warn!(
            "aucune adresse audio publique : chaque client recevra l'adresse par laquelle il \
             joint le serveur, ce qui ne fonctionne pas dans Docker ni derrière un NAT ; \
             définir DISVOICE_PUBLIC_AUDIO_ADDRESS (ou public_audio_address dans [network])"
        );
    }
    Ok((udp, announced))
}

/// Base et configuration prêtes : réseau à écouter, miroir éventuel.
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
    if let Some(public) = options.public_audio_address {
        network.public_audio_address = Some(public);
    }
    Ok((network, mirror))
}

/// Miroir prêt à tourner.
type PendingMirror = (MirrorPaths, Booted, mpsc::Receiver<()>);

/// Lien par lequel les sessions préviennent le miroir, s'il y en a un.
fn link_mirror(mirror: Option<(MirrorPaths, Booted)>) -> (MirrorLink, Option<PendingMirror>) {
    match mirror {
        Some((paths, booted)) => {
            let (link, signals) = MirrorLink::channel();
            (link, Some((paths, booted, signals)))
        }
        None => (MirrorLink::Off, None),
    }
}

/// Ouvre le port WebSocket ; rend aussi l'adresse effective (port 0).
async fn bind_websocket(
    network: &NetworkConfig,
    fingerprint: &str,
) -> Result<(TcpListener, SocketAddr), StartError> {
    let address = SocketAddr::new(network.bind_address, network.websocket_port);
    let tcp = TcpListener::bind(address).await?;
    let local_addr = tcp.local_addr()?;
    tracing::info!("écoute WebSocket TLS sur {local_addr}, empreinte du certificat {fingerprint}");
    Ok((tcp, local_addr))
}

/// Plafond de débit d'un partage d'écran (F125), lu en base.
async fn share_cap(database: &Database) -> Result<disvoice_protocol::VideoBitrate, StartError> {
    let settings = database.call(|store| store.server_settings()).await??;
    Ok(settings.share_max_bitrate)
}

/// Démarre le serveur : prépare données et certificat, prépare la base et
/// le fichier de configuration, puis écoute.
pub async fn start(options: ServerOptions) -> Result<RunningServer, StartError> {
    let prepared = {
        let data_dir = options.data_dir.clone();
        tokio::task::spawn_blocking(move || prepare(&data_dir)).await??
    };
    let revisions = LayoutRevisions::default();
    let (network, mirror) = configure(&prepared.database, &options, &revisions).await?;
    let admin_token = pending_admin_token(&prepared.database).await?;
    let fingerprint = prepared.tls.fingerprint();
    let (tcp, local_addr) = bind_websocket(&network, &fingerprint).await?;
    let (udp, announced) = bind_audio(&network).await?;
    let layout = prepared.database.call(|store| store.layout()).await??;
    let muted = prepared
        .database
        .call(|store| store.muted_users())
        .await??;
    let share_cap = share_cap(&prepared.database).await?;
    let hub = crate::hub::spawn(&layout);
    let muted = muted.into_iter().collect();
    let (voice, voice_task) = crate::voice::spawn(udp, announced, hub.clone(), muted, share_cap)?;
    let (attempts, attempt_queue) = mpsc::channel(ATTEMPT_QUEUE);
    let (link, mirror) = link_mirror(mirror);
    let context = Arc::new(Context {
        hub,
        voice,
        layout_revisions: revisions,
        mute_revisions: crate::voice::MuteRevisions::default(),
        tls: prepared.tls.acceptor()?,
        database: prepared.database,
        data_dir: options.data_dir,
        network,
        clock: options.clock,
        attempts,
        mirror: link,
    });
    let mirror = mirror.map(|(paths, booted, signals)| {
        mirror::spawn(
            Arc::clone(&context),
            paths,
            booted,
            signals,
            options.poll_interval,
        )
    });
    let (shutdown, shutdown_signal) = oneshot::channel();
    let limiter = AttemptLimiter::new(LimiterPolicy::DEFAULT);
    let task = tokio::spawn(listener::run(
        tcp,
        context,
        limiter,
        attempt_queue,
        shutdown_signal,
    ));
    Ok(RunningServer {
        local_addr,
        fingerprint,
        admin_token,
        shutdown,
        task,
        voice: voice_task,
        mirror,
    })
}
