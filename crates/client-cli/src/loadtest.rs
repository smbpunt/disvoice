//! Sous-commande `loadtest` : N clients en vocal, répartis sur plusieurs
//! canaux, avec un nombre fixe de locuteurs simultanés par canal ; mesure
//! les pertes, les trames mal attribuées, le délai de relais et la mémoire
//! du serveur, puis rend un verdict (code de sortie non nul en cas d'échec).
//!
//! Déroulé : un admin prépare les canaux, les clients se connectent et
//! entrent dans leur canal, les locuteurs émettent des trames d'amorçage
//! jusqu'à ce que chacun entende tous les locuteurs de son canal, puis
//! chaque locuteur émet exactement `seconds × 50` trames mesurées.
//!
//! Avec `--screen` (charge du prototype T19), en même temps : des partages
//! d'écran synthétiques, chacun dans son canal avec ses spectateurs, pris
//! parmi les clients vocaux. Les partageurs partagent dès leur entrée ; les
//! spectateurs regardent `--watch-after` secondes après le début de la
//! mesure. Les canaux des partages ont donc plus de membres que les
//! autres, mais chaque canal garde ses locuteurs : le nombre de trames
//! audio relayées reste celui de la répartition égale (`Σ locuteurs ×
//! (membres − 1)`).

mod client;
mod memory;
mod plans;
mod report;
mod server;
mod setup;
mod sharing;
mod stats;
mod video;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_client_core::{ConnectRequest, KnownServers, ServerAddress};
use disvoice_protocol::{Nickname, ServerPassword};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinSet;

use client::{ClientPlan, ClientResult, ClientShared, Part, Phase, Progress, Roster};
use memory::{MemorySource, MemoryWatch};
use server::SpawnedServer;
use sharing::{ScreenPart, ScreenSettings};
use stats::MemoryReading;

/// Authentifications simultanées (le serveur bloque une IP au-delà de 5).
const CONNECT_SLOTS: usize = 4;

/// Attente des trames en route après la fin de l'émission.
const DRAIN: Duration = Duration::from_secs(2);

/// Arguments de `disvoice-cli loadtest`.
#[derive(Debug, clap::Args)]
pub(crate) struct LoadtestArgs {
    /// Adresse du serveur (hôte:port) ; inutile avec --server-bin.
    address: Option<String>,
    /// Nombre de clients simulés.
    #[arg(long, default_value_t = 50)]
    clients: usize,
    /// Nombre de canaux vocaux entre lesquels les répartir.
    #[arg(long, default_value_t = 5)]
    channels: usize,
    /// Locuteurs simultanés par canal (les autres écoutent).
    #[arg(long, default_value_t = 5)]
    speakers_per_channel: usize,
    /// Durée de la mesure, en secondes.
    #[arg(long, default_value_t = 30)]
    seconds: u64,
    /// Délai maximal pour que tous entrent et s'entendent, en secondes.
    #[arg(long, default_value_t = 90)]
    setup_timeout: u64,
    /// Mot de passe du serveur, s'il en demande un.
    #[arg(long, env = "DISVOICE_PASSWORD", hide_env_values = true)]
    password: Option<String>,
    /// Jeton admin du premier démarrage, pour créer les canaux du test.
    #[arg(long)]
    admin_token: Option<String>,
    /// Lance ce binaire `disvoice-server` sur la boucle locale (dossier
    /// temporaire, identité du client admin) et mesure sa mémoire.
    #[arg(long, conflicts_with_all = ["address", "server_pid", "docker_container"])]
    server_bin: Option<PathBuf>,
    /// PID du serveur, pour mesurer sa mémoire.
    #[arg(long, conflicts_with = "docker_container")]
    server_pid: Option<u32>,
    /// Conteneur Docker du serveur, pour mesurer sa mémoire (`docker stats`).
    #[arg(long)]
    docker_container: Option<String>,
    /// Pertes maximales, en pourcentage des trames attendues.
    #[arg(long, default_value_t = 1.0)]
    max_loss_percent: f64,
    /// Délai de relais maximal au 95e centile, en millisecondes. Budget de
    /// la spec (bouche-oreille < 80 ms en réseau local) moins une trame
    /// de 20 ms et le tampon de gigue minimal de 20 ms.
    #[arg(long, default_value_t = 40.0)]
    max_p95_delay_ms: f64,
    /// Mémoire maximale du serveur (pic de RSS), en Mio (spec : < 256).
    #[arg(long, default_value_t = 256.0)]
    max_rss_mib: f64,
    /// Ajoute des partages d'écran synthétiques (charge du prototype T19).
    #[arg(long)]
    screen: bool,
    /// Partages d'écran, chacun dans son canal (avec --screen).
    #[arg(long, default_value_t = 3, requires = "screen")]
    shares: usize,
    /// Spectateurs par partage, pris parmi les clients (avec --screen).
    #[arg(long, default_value_t = 10, requires = "screen")]
    viewers_per_share: usize,
    /// Débit d'un partage, en kbit/s (avec --screen).
    #[arg(long, default_value_t = 6000, requires = "screen")]
    share_kbps: u32,
    /// Images par seconde d'un partage (avec --screen).
    #[arg(long, default_value_t = 30, requires = "screen")]
    share_fps: u32,
    /// Délai entre le début de la mesure et `watch_share`, en secondes.
    #[arg(long, default_value_t = 2, requires = "screen")]
    watch_after: u64,
    /// Première image après `watch_share` maximale au 95e centile, en
    /// millisecondes (critère de T19 : < 1 s).
    #[arg(long, default_value_t = 1000.0, requires = "screen")]
    max_first_frame_ms: f64,
}

/// Lance la sous-commande.
pub(crate) fn run(dir: &Path, args: LoadtestArgs) -> anyhow::Result<()> {
    if args.clients == 0 || args.channels == 0 || args.seconds == 0 {
        bail!("--clients, --channels et --seconds doivent être positifs");
    }
    let identity = crate::load_identity(dir)?;
    let spawned = match &args.server_bin {
        Some(binary) => Some(SpawnedServer::start(
            binary,
            identity.public_key(),
            args.clients + 1,
        )?),
        None => None,
    };
    let outcome = run_against(dir, &args, identity, spawned.as_ref());
    if let Some(server) = spawned {
        server.stop();
    }
    outcome
}

fn run_against(
    dir: &Path,
    args: &LoadtestArgs,
    identity: disvoice_client_core::Identity,
    spawned: Option<&SpawnedServer>,
) -> anyhow::Result<()> {
    let (address, known_dir, memory) = match spawned {
        Some(server) => (
            server.address().to_string(),
            server.dir().join("client"),
            Some(MemorySource::Pid(server.pid())),
        ),
        None => (
            args.address
                .clone()
                .context("adresse du serveur manquante")?,
            dir.to_path_buf(),
            memory_source(args),
        ),
    };
    let known = KnownServers::load(&known_dir)?;
    let request = ConnectRequest {
        address: address
            .parse::<ServerAddress>()
            .context("adresse invalide")?,
        nickname: Nickname::new("charge-admin")?,
        password: args
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("mot de passe invalide")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    let measured =
        runtime.block_on(orchestrate(args, request, identity, known, memory.as_ref()))?;
    report::print(args, &measured, memory.as_ref())
}

fn memory_source(args: &LoadtestArgs) -> Option<MemorySource> {
    match (&args.server_pid, &args.docker_container) {
        (Some(pid), _) => Some(MemorySource::Pid(*pid)),
        (None, Some(container)) => Some(MemorySource::Docker(container.clone())),
        (None, None) => None,
    }
}

/// Résultat brut d'un test.
pub(crate) struct Measured {
    clients: Vec<ClientResult>,
    setup: Duration,
    memory: MemoryReading,
    frames_per_speaker: u64,
}

/// Prépare les canaux, lance les clients et fait avancer les phases.
async fn orchestrate(
    args: &LoadtestArgs,
    admin: ConnectRequest,
    identity: disvoice_client_core::Identity,
    mut known: KnownServers,
    memory: Option<&MemorySource>,
) -> anyhow::Result<Measured> {
    let started = Instant::now();
    let channels = setup::prepare_channels(&admin, &identity, &mut known, args).await?;
    let watch = match memory.cloned() {
        Some(source) => {
            Some(tokio::task::spawn_blocking(move || MemoryWatch::start(&source)).await??)
        }
        None => None,
    };
    let frames = args.seconds * 50;
    let shared = Arc::new(shared(args, admin, known, frames));
    let plans = plans::of(args, &channels)?;
    let (phase, phase_rx) = watch::channel(Phase::Joining);
    let (progress_tx, mut progress) = mpsc::channel(args.clients * 2);
    let mut tasks = spawn_clients(&plans, &shared, &phase_rx, &progress_tx);
    drop(progress_tx);
    let deadline = started + Duration::from_secs(args.setup_timeout);
    let roster = wait_joined(&plans, &mut progress, &mut tasks, deadline).await?;
    phase.send_replace(Phase::WarmUp(Arc::new(roster)));
    wait_ready(args.clients, &mut progress, &mut tasks, deadline).await?;
    let setup = started.elapsed();
    println!(
        "Tous les clients s'entendent après {:.1} s ; mesure de {} s…",
        setup.as_secs_f64(),
        args.seconds
    );
    phase.send_replace(Phase::Measure);
    tokio::time::sleep(Duration::from_secs(args.seconds) + DRAIN).await;
    phase.send_replace(Phase::Done);
    Ok(Measured {
        memory: peak_memory(watch).await?,
        clients: collect(tasks).await?,
        setup,
        frames_per_speaker: frames,
    })
}

/// Ce que partagent les clients simulés.
fn shared(
    args: &LoadtestArgs,
    request: ConnectRequest,
    known: KnownServers,
    frames: u64,
) -> ClientShared {
    ClientShared {
        request,
        tag: run_tag(),
        known,
        connect_slots: Semaphore::new(CONNECT_SLOTS),
        frames,
        screen: ScreenSettings {
            kbps: args.share_kbps,
            fps: args.share_fps,
            watch_after: Duration::from_secs(args.watch_after),
        },
    }
}

/// Arrête la mesure de mémoire du serveur et rend son pic.
async fn peak_memory(watch: Option<MemoryWatch>) -> anyhow::Result<MemoryReading> {
    let Some(watch) = watch else {
        return Ok(MemoryReading::NotRequested);
    };
    Ok(
        match tokio::task::spawn_blocking(|| watch.finish()).await? {
            Some(kib) => MemoryReading::Peak(kib),
            None => MemoryReading::Unreadable,
        },
    )
}

/// Lance un client simulé par plan.
fn spawn_clients(
    plans: &[ClientPlan],
    shared: &Arc<ClientShared>,
    phase: &watch::Receiver<Phase>,
    progress: &mpsc::Sender<Progress>,
) -> JoinSet<anyhow::Result<ClientResult>> {
    let mut tasks = JoinSet::new();
    for plan in plans {
        tasks.spawn(client::run(
            *plan,
            Arc::clone(shared),
            phase.clone(),
            progress.clone(),
        ));
    }
    tasks
}

/// Bilans des clients, dans l'ordre des plans.
async fn collect(
    mut tasks: JoinSet<anyhow::Result<ClientResult>>,
) -> anyhow::Result<Vec<ClientResult>> {
    let mut clients = Vec::new();
    while let Some(result) = tasks.join_next().await {
        clients.push(result.context("client simulé interrompu")??);
    }
    clients.sort_by_key(|client| client.plan.index);
    Ok(clients)
}

/// Suffixe des pseudos de ce lancement : de nouvelles identités à chaque
/// fois ne doivent pas réclamer des pseudos déjà pris (F04).
fn run_tag() -> String {
    format!("{:06x}", crate::synthetic::now_us() & 0xFF_FFFF)
}

/// Attend que tous les clients soient dans leur canal ; rend les
/// locuteurs et le partageur de chaque canal.
async fn wait_joined(
    plans: &[ClientPlan],
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
) -> anyhow::Result<Roster> {
    let mut roster = Roster::default();
    for _ in plans {
        match next_progress(progress, tasks, deadline, "entrée dans les canaux").await? {
            Progress::Joined { index, user } => {
                let plan = plans.get(index).context("client inconnu")?;
                if plan.part == Part::Speaker {
                    roster.speakers.entry(plan.channel).or_default().push(user);
                }
                if plan.screen == ScreenPart::Sharer {
                    roster.sharers.insert(plan.channel, user);
                }
            }
            Progress::Ready { .. } => bail!("client prêt avant la phase d'amorçage"),
        }
    }
    Ok(roster)
}

/// Attend que chaque client entende tous les locuteurs de son canal.
async fn wait_ready(
    clients: usize,
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
) -> anyhow::Result<()> {
    let mut ready = vec![false; clients];
    for _ in 0..clients {
        match next_progress(progress, tasks, deadline, "amorçage de l'audio").await {
            Ok(Progress::Ready { index }) => {
                *ready.get_mut(index).context("client inconnu")? = true;
            }
            Ok(Progress::Joined { .. }) => bail!("client entré deux fois"),
            Err(error) => {
                let waiting: Vec<usize> = (0..clients).filter(|index| !ready[*index]).collect();
                return Err(
                    error.context(format!("clients qui n'entendent pas tout : {waiting:?}"))
                );
            }
        }
    }
    Ok(())
}

/// Prochain avancement ; échec si un client s'arrête ou si le délai expire.
async fn next_progress(
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
    step: &str,
) -> anyhow::Result<Progress> {
    let deadline = tokio::time::Instant::from_std(deadline);
    tokio::select! {
        received = progress.recv() => received.context("plus aucun client"),
        Some(ended) = tasks.join_next() => match ended {
            Ok(Ok(_)) => bail!("un client s'est arrêté pendant : {step}"),
            Ok(Err(error)) => Err(error.context(format!("pendant : {step}"))),
            Err(error) => Err(anyhow::Error::new(error).context(format!("pendant : {step}"))),
        },
        () = tokio::time::sleep_until(deadline) => bail!("délai dépassé pendant : {step}"),
    }
}
