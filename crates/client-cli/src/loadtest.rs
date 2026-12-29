//! `loadtest` subcommand: N clients in voice, spread over several channels,
//! with a fixed number of simultaneous speakers per channel; measures
//! losses, misattributed frames, relay delay and server memory, then gives
//! a verdict (non-zero exit code on failure).
//!
//! Flow: an admin prepares the channels, the clients connect and join
//! their channel, the speakers send warm-up frames until everyone hears
//! all the speakers of their channel, then each speaker sends exactly
//! `seconds × 50` measured frames.
//!
//! With `--screen` or `--webcams`, synthetic videos at the same time, sent and
//! watched by the voice clients (`plans`): shares each in its own channel, or
//! webcams, and shares, all in the first one. Senders open their session as
//! soon as they join; everyone starts watching `--watch-after` seconds after
//! the measurement starts. Those channels have more members than the others,
//! but every channel keeps its speakers: the number of relayed audio frames
//! stays `Σ speakers × (members − 1)`.
//!
//! With `--music`, a piece of music in every channel at the same time
//! (`music`), heard by all from the warm-up on.

mod args;
mod client;
mod cpu;
mod memory;
mod music;
mod plans;
mod report;
mod server;
mod setup;
mod sharing;
mod stats;
mod video;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_client_core::{ConnectRequest, Identity, KnownServers, ServerAddress};
use disvoice_protocol::{ChannelId, Nickname, ServerPassword};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinSet;

pub(crate) use args::LoadtestArgs;
use client::{ClientPlan, ClientResult, ClientShared, Part, Phase, Progress, Roster};
use cpu::CpuReading;
use memory::{MemorySource, MemoryWatch};
use music::{Bustle, MusicKey, MusicProgram};
use server::SpawnedServer;
use sharing::ScreenSettings;
use stats::MemoryReading;

/// Simultaneous authentications (the server blocks an IP beyond 5).
const CONNECT_SLOTS: usize = 4;

/// Time for the videos to be under way once asked for.
const SETTLING: Duration = Duration::from_secs(2);

/// Wait for in-flight frames after sending ends.
const DRAIN: Duration = Duration::from_secs(2);

/// Runs the subcommand.
pub(crate) fn run(dir: &Path, args: LoadtestArgs) -> anyhow::Result<()> {
    args.check()?;
    let identity = crate::load_identity(dir)?;
    let music = music::key(&args.music, dir)?;
    let spawned = match &args.server_bin {
        Some(binary) => Some(SpawnedServer::start(
            binary,
            identity.public_key(),
            args.clients + args.music.people() + 1,
            (&args.video, music.as_ref().map(MusicKey::public)),
        )?),
        None => None,
    };
    let outcome = run_against(dir, &args, (identity, music), spawned.as_ref());
    if let Some(server) = spawned {
        server.stop();
    }
    outcome
}

fn run_against(
    dir: &Path,
    args: &LoadtestArgs,
    (identity, music): (Identity, Option<MusicKey>),
    spawned: Option<&SpawnedServer>,
) -> anyhow::Result<()> {
    let (address, known_dir, memory) = match spawned {
        Some(server) => (
            server.address().to_string(),
            server.dir().join("client"),
            Some(MemorySource::Pid(server.pid())),
        ),
        None => (
            args.address.clone().context("server address missing")?,
            dir.to_path_buf(),
            memory_source(args),
        ),
    };
    let known = KnownServers::load(&known_dir)?;
    let request = ConnectRequest {
        address: address
            .parse::<ServerAddress>()
            .context("invalid address")?,
        nickname: Nickname::new("charge-admin")?,
        password: args
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("invalid password")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    let measured = runtime.block_on(orchestrate(
        args,
        (request, identity, known),
        music,
        memory.as_ref(),
    ))?;
    report::print(args, &measured, memory.as_ref())
}

fn memory_source(args: &LoadtestArgs) -> Option<MemorySource> {
    match (&args.server_pid, &args.docker_container) {
        (Some(pid), _) => Some(MemorySource::Pid(*pid)),
        (None, Some(container)) => Some(MemorySource::Docker(container.clone())),
        (None, None) => None,
    }
}

/// Raw result of a test.
pub(crate) struct Measured {
    clients: Vec<ClientResult>,
    setup: Duration,
    memory: MemoryReading,
    /// Processor time of the server, in percent of one core.
    cpu_percent: Option<f64>,
    frames_per_speaker: u64,
    /// What was heard of the music, if there was some.
    music: Option<music::Summary>,
}

/// Prepares the channels, starts the clients and advances the phases.
async fn orchestrate(
    args: &LoadtestArgs,
    (admin, identity, mut known): (ConnectRequest, Identity, KnownServers),
    music: Option<MusicKey>,
    memory: Option<&MemorySource>,
) -> anyhow::Result<Measured> {
    let started = Instant::now();
    let channels = setup::prepare_channels(&admin, &identity, &mut known, args).await?;
    let watch = watch_memory(memory).await?;
    let frames = args.seconds * 50;
    let program = match &music {
        Some(key) => Some(MusicProgram::start(&args.music, &admin.address, key).await?),
        None => None,
    };
    let conductor = (admin.clone(), identity, known.clone());
    let shared = Arc::new(shared(args, admin, known, (frames, channels.text)));
    let plans = plans::of(args, &channels.voice)?;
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
    let bustle = program
        .is_some()
        .then(|| Bustle::start(&args.music, conductor, &channels, &shared));
    let cpu_percent = measure_cpu(args, memory).await?;
    tokio::time::sleep(DRAIN).await;
    phase.send_replace(Phase::Done);
    let clients = collect(tasks).await?;
    let music = end_music(bustle, program, &clients).await?;
    Ok(Measured {
        memory: peak_memory(watch).await?,
        clients,
        music,
        setup,
        cpu_percent,
        frames_per_speaker: frames,
    })
}

/// Ends the music, if there was some; what was heard of it.
async fn end_music(
    bustle: Option<Bustle>,
    program: Option<MusicProgram>,
    clients: &[ClientResult],
) -> anyhow::Result<Option<music::Summary>> {
    let summary = match bustle {
        Some(bustle) => Some(music::summarize(clients, bustle.finish().await?)),
        None => None,
    };
    if let Some(program) = program {
        program.stop().await?;
    }
    Ok(summary)
}

/// Starts to watch the memory of the server, if there is a way to it.
async fn watch_memory(memory: Option<&MemorySource>) -> anyhow::Result<Option<MemoryWatch>> {
    Ok(match memory.cloned() {
        Some(source) => {
            Some(tokio::task::spawn_blocking(move || MemoryWatch::start(&source)).await??)
        }
        None => None,
    })
}

/// Waits for the end of the measurement; returns the processor time of the
/// server meanwhile, once everything it relays is under way.
async fn measure_cpu(
    args: &LoadtestArgs,
    source: Option<&MemorySource>,
) -> anyhow::Result<Option<f64>> {
    let end = tokio::time::Instant::now() + Duration::from_secs(args.seconds);
    let settled = if args.video.any() {
        Duration::from_secs(args.video.watch_after) + SETTLING
    } else {
        Duration::ZERO
    };
    tokio::time::sleep(settled.min(Duration::from_secs(args.seconds) / 2)).await;
    let start = read_cpu(source).await?;
    tokio::time::sleep_until(end).await;
    let end = read_cpu(source).await?;
    Ok(start.zip(end).map(|(start, end)| start.percent_until(&end)))
}

async fn read_cpu(source: Option<&MemorySource>) -> anyhow::Result<Option<CpuReading>> {
    let Some(source) = source.cloned() else {
        return Ok(None);
    };
    Ok(tokio::task::spawn_blocking(move || CpuReading::now(&source)).await?)
}

/// What the simulated clients share.
fn shared(
    args: &LoadtestArgs,
    request: ConnectRequest,
    known: KnownServers,
    (frames, music_from): (u64, Option<ChannelId>),
) -> ClientShared {
    ClientShared {
        request,
        tag: run_tag(),
        known,
        connect_slots: Semaphore::new(CONNECT_SLOTS),
        frames,
        screen: ScreenSettings::of(args),
        music_from,
    }
}

/// Stops the server memory measurement and returns its peak.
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

/// Starts one simulated client per plan.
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

/// Client results, in plan order.
async fn collect(
    mut tasks: JoinSet<anyhow::Result<ClientResult>>,
) -> anyhow::Result<Vec<ClientResult>> {
    let mut clients = Vec::new();
    while let Some(result) = tasks.join_next().await {
        clients.push(result.context("simulated client interrupted")??);
    }
    clients.sort_by_key(|client| client.plan.index);
    Ok(clients)
}

/// Suffix of the nicknames of this run: fresh identities each time must not
/// claim nicknames already taken (F04).
fn run_tag() -> String {
    format!("{:06x}", crate::synthetic::now_us() & 0xFF_FFFF)
}

/// Waits until all clients are in their channel; returns the speakers and
/// the videos of each channel.
async fn wait_joined(
    plans: &[ClientPlan],
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
) -> anyhow::Result<Roster> {
    let mut roster = Roster::default();
    for _ in plans {
        match next_progress(progress, tasks, deadline, "joining the channels").await? {
            Progress::Joined { index, user } => {
                let plan = plans.get(index).context("unknown client")?;
                if plan.part == Part::Speaker {
                    roster.speakers.entry(plan.channel).or_default().push(user);
                }
                if plan.screen.shares || plan.screen.films {
                    let videos = roster.videos.entry(plan.channel).or_default();
                    videos.extend(plan.screen.kinds().map(|kind| (user, kind)));
                }
            }
            Progress::Ready { .. } => bail!("client ready before the warm-up phase"),
        }
    }
    Ok(roster)
}

/// Waits until every client hears all the speakers of its channel.
async fn wait_ready(
    clients: usize,
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
) -> anyhow::Result<()> {
    let mut ready = vec![false; clients];
    for _ in 0..clients {
        match next_progress(progress, tasks, deadline, "audio warm-up").await {
            Ok(Progress::Ready { index }) => {
                *ready.get_mut(index).context("unknown client")? = true;
            }
            Ok(Progress::Joined { .. }) => bail!("client joined twice"),
            Err(error) => {
                let waiting: Vec<usize> = (0..clients).filter(|index| !ready[*index]).collect();
                return Err(
                    error.context(format!("clients that do not hear everything: {waiting:?}"))
                );
            }
        }
    }
    Ok(())
}

/// Next progress report; fails if a client stops or the deadline expires.
async fn next_progress(
    progress: &mut mpsc::Receiver<Progress>,
    tasks: &mut JoinSet<anyhow::Result<ClientResult>>,
    deadline: Instant,
    step: &str,
) -> anyhow::Result<Progress> {
    let deadline = tokio::time::Instant::from_std(deadline);
    tokio::select! {
        received = progress.recv() => received.context("no client left"),
        Some(ended) = tasks.join_next() => match ended {
            Ok(Ok(_)) => bail!("a client stopped during: {step}"),
            Ok(Err(error)) => Err(error.context(format!("during: {step}"))),
            Err(error) => Err(anyhow::Error::new(error).context(format!("during: {step}"))),
        },
        () = tokio::time::sleep_until(deadline) => bail!("deadline exceeded during: {step}"),
    }
}
