//! Démarrage et arrêt du serveur.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use disvoice_protocol::AdminToken;
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::auth::admin_token::AdminTokenStore;
use crate::auth::limiter::{AttemptLimiter, LimiterPolicy};
use crate::auth::password::{self, PasswordDigest, PasswordError};
use crate::bootstrap::{
    BootstrapStore, CarriedSettings, InitialLayout, InitialSettings, SeedOutcome, carry_over,
    seed_if_empty,
};
use crate::clock::{Clock, SystemClock};
use crate::config::Config;
use crate::hub::LayoutRevisions;
use crate::net::tls::{TlsError, TlsIdentity};
use crate::net::{Context, listener};
use crate::random::{self, RandomError};
use crate::server_info::LayoutStore;
use crate::storage::{Database, StoreError};
use crate::voice::VoiceTask;

/// Nom du fichier de base dans le dossier de données.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Capacité de la file des tentatives de connexion.
const ATTEMPT_QUEUE: usize = 1024;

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
    /// Tâche de préparation interrompue.
    #[error("préparation interrompue : {0}")]
    Join(#[from] tokio::task::JoinError),
}

impl From<PasswordError> for StartError {
    fn from(error: PasswordError) -> Self {
        StartError::Password(error.to_string())
    }
}

/// Paramètres de démarrage.
pub struct ServerOptions {
    /// Configuration lue dans le fichier TOML.
    pub config: Config,
    /// Dossier de données : base SQLite et certificat TLS.
    pub data_dir: PathBuf,
    /// Horloge (système en production, manuelle en test).
    pub clock: Arc<dyn Clock>,
}

impl ServerOptions {
    /// Options avec l'horloge système.
    pub fn new(config: Config, data_dir: PathBuf) -> Self {
        Self {
            config,
            data_dir,
            clock: Arc::new(SystemClock),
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

    /// Arrête l'écoute, déconnecte les sessions (`server_shutdown`) et
    /// ferme le port audio : au retour, les deux ports sont libérés et un
    /// nouveau serveur peut les reprendre.
    pub async fn shutdown(self) {
        // La boucle d'écoute a pu s'arrêter d'elle-même.
        let _ = self.shutdown.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt de la boucle d'écoute : {error}");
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

/// Réglages du premier démarrage : mot de passe haché (calcul bloquant)
/// et nouveau jeton admin.
fn initial_settings(config: &Config, clock: &dyn Clock) -> Result<InitialSettings, StartError> {
    let password: Option<PasswordDigest> =
        config.password.as_ref().map(password::hash).transpose()?;
    Ok(InitialSettings {
        name: config.name.clone(),
        password,
        admin_token: random::admin_token()?,
        now: clock.now(),
    })
}

/// Amorce la base au premier démarrage (F52), y recopie admins, maximum
/// d'utilisateurs et débit par défaut du fichier, et rend le jeton admin
/// encore valide, affiché dans les logs (F42). Le mot de passe n'est haché
/// que si la base est vide.
async fn initialize_database(
    database: &Database,
    config: &Config,
    clock: &Arc<dyn Clock>,
) -> Result<Option<AdminToken>, StartError> {
    if !database.call(|store| store.is_initialized()).await?? {
        let seed = {
            let (config, clock) = (config.clone(), Arc::clone(clock));
            tokio::task::spawn_blocking(move || initial_settings(&config, clock.as_ref())).await??
        };
        let layout = InitialLayout::from_config(config);
        let outcome = database
            .call(move |store| seed_if_empty(store, &seed, &layout))
            .await??;
        if outcome == SeedOutcome::Seeded {
            tracing::info!(
                "premier démarrage : réglages et canaux recopiés depuis la configuration"
            );
        }
    }
    let carried = CarriedSettings::from_config(config, clock.now());
    database
        .call(move |store| carry_over(store, &carried))
        .await??;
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
async fn bind_audio(config: &Config) -> Result<(UdpSocket, Option<SocketAddr>), StartError> {
    let network = &config.network;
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

/// Démarre le serveur : prépare données et certificat, amorce la base au
/// premier démarrage, puis écoute.
pub async fn start(options: ServerOptions) -> Result<RunningServer, StartError> {
    let ServerOptions {
        config,
        data_dir,
        clock,
    } = options;
    let prepared = {
        let data_dir = data_dir.clone();
        tokio::task::spawn_blocking(move || prepare(&data_dir)).await??
    };
    let admin_token = initialize_database(&prepared.database, &config, &clock).await?;
    let address = SocketAddr::new(config.network.bind_address, config.network.websocket_port);
    let tcp = TcpListener::bind(address).await?;
    let local_addr = tcp.local_addr()?;
    let fingerprint = prepared.tls.fingerprint();
    tracing::info!("écoute WebSocket TLS sur {local_addr}, empreinte du certificat {fingerprint}");
    let (udp, announced) = bind_audio(&config).await?;
    let layout = prepared.database.call(|store| store.layout()).await??;
    let hub = crate::hub::spawn(&layout);
    let (voice, voice_task) = crate::voice::spawn(udp, announced, hub.clone())?;
    let (attempts, attempt_queue) = mpsc::channel(ATTEMPT_QUEUE);
    let context = Arc::new(Context {
        hub,
        voice,
        layout_revisions: LayoutRevisions::default(),
        tls: prepared.tls.acceptor()?,
        database: prepared.database,
        data_dir,
        network: config.network,
        clock,
        attempts,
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
    })
}
