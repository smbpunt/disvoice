//! `disvoice-music` binary: the music program of a Disvoice server (F545).
//!
//! Its logs say what it does, never what is asked: no text of a search, no
//! link, no address. Its public key, to declare on the server, is said at
//! each start.

use std::ffi::OsStr;
use std::io;
use std::num::NonZeroU64;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use disvoice_music::link::{Delays, Link};
use disvoice_music::sounds::{SoundLimits, Sounds, empty_folder};
use disvoice_music::update::{
    ARCHIVE, ReleaseKey, ReleaseSite, UpdateDelays, UpdateSettings, Updates,
};
use disvoice_music::ytdlp::{Gate, RunLimits, SystemClock, YtDlp, YtDlpSettings, limits};
use disvoice_music::{CompanionKey, Engine, ServerAddress};
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

/// Time before a `yt-dlp` given by the admin that did not run is tried again:
/// a machine that has just started can be too slow for it.
const INSTALL_AGAIN: Duration = Duration::from_secs(60);

/// Longest wait for the end of what is in progress, once asked to stop.
const STOP: Duration = Duration::from_secs(3);

/// Libraries that write in their detailed logs what must stay out of them:
/// every message, searches included; every address, signed links included.
const SILENCED: [&str; 4] = ["tungstenite", "tokio_tungstenite", "hyper", "reqwest"];

/// Music program of a Disvoice server: runs yt-dlp for its voice channels.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Address of the Disvoice server: host, host:port or [ipv6]:port.
    #[arg(long, env = "DISVOICE_MUSIC_SERVER")]
    server: ServerAddress,
    /// Folder of the program: its key, yt-dlp, and its temporary files, 2 GB
    /// of sounds at most.
    #[arg(long, env = "DISVOICE_MUSIC_DATA_DIR")]
    data_dir: PathBuf,
    /// Executable of yt-dlp to use as it is: the standalone one of its
    /// project, not the script that needs Python. It is then never updated.
    /// Without this option, the program downloads yt-dlp from GitHub, checks
    /// its signature, and keeps it up to date by itself.
    #[arg(long, env = "DISVOICE_MUSIC_YT_DLP")]
    yt_dlp: Option<PathBuf>,
    /// JavaScript engine for yt-dlp, used only when it fails without one:
    /// deno:/path or quickjs:/path.
    #[arg(long, env = "DISVOICE_MUSIC_JS_ENGINE")]
    js_engine: Option<Engine>,
    /// Most processes and threads for yt-dlp. The system counts everything the
    /// account of this program runs on the machine: give it only if this
    /// account does nothing else, as in the Docker image.
    #[arg(long, env = "DISVOICE_MUSIC_MAX_PROCESSES")]
    max_processes: Option<NonZeroU64>,
}

fn main() -> ExitCode {
    // Before anything else: this process is about to become `yt-dlp`.
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().as_deref() == Some(OsStr::new(limits::LAUNCHER_ARGUMENT)) {
        eprintln!("not started: {}", limits::launch(arguments));
        return ExitCode::FAILURE;
    }
    let args = Args::parse();
    let asked = std::env::var(EnvFilter::DEFAULT_ENV).unwrap_or_default();
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_ansi(false)
        .with_env_filter(filter(&asked))
        .init();
    match start(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// What is `asked` in `RUST_LOG`, or `info`; the [`SILENCED`] libraries are kept out whatever is
/// asked.
fn filter(asked: &str) -> EnvFilter {
    let kept: Vec<&str> = asked
        .split(',')
        .filter(|directive| !SILENCED.iter().any(|name| directive.contains(name)))
        .collect();
    let filter = match kept.join(",") {
        nothing if nothing.is_empty() => "info".into(),
        kept => EnvFilter::try_new(kept).unwrap_or_else(|_| "info".into()),
    };
    // `hyper` also stands for the libraries whose names start with it.
    SILENCED
        .iter()
        .filter_map(|name| format!("{name}=warn").parse().ok())
        .fold(filter, EnvFilter::add_directive)
}

fn start(args: Args) -> anyhow::Result<()> {
    let data = std::path::absolute(&args.data_dir).context("data folder")?;
    let work = data.join("work");
    // Private, like the data folder it makes at the first start, and emptied:
    // a program killed in the middle leaves files there.
    let folder = || format!("data folder {}", data.display());
    empty_folder(&work).map_err(|error| explained(error, &data))?;
    let key = CompanionKey::load_or_create(&data)?;
    tracing::info!(
        "key of this program, for the server file, section [playback]: companion_key = \"{}\"",
        key.public_key().to_hex()
    );
    let settings = YtDlpSettings {
        launcher: std::env::current_exe().context("path of this program")?,
        work,
        engine: args.js_engine,
        limits: RunLimits {
            processes: args.max_processes.map(NonZeroU64::get),
            ..RunLimits::default()
        },
        gate: Gate::open(&data, Arc::new(SystemClock)),
    };
    let link = Link {
        address: args.server,
        key,
        delays: Delays::default(),
    };
    let extractor = Arc::new(YtDlp::new(settings));
    let supply = match args.yt_dlp {
        Some(path) => Supply::Fixed(std::path::absolute(path)?),
        None => Supply::Updated(Box::new(updates(&extractor, &data)?)),
    };
    let sounds = Sounds::new(extractor, &data.join("sounds"), SoundLimits::default());
    let sounds = Arc::new(sounds.with_context(folder)?);
    let runtime = tokio::runtime::Runtime::new()?;
    let served = runtime.block_on(serve(link, &sounds, supply));
    // What still runs is killed with it. An archive being unpacked is not
    // waited for: what is left of it is removed at the next start.
    runtime.shutdown_timeout(STOP);
    served
}

/// Why the data folder cannot be used. One that belongs to another account is
/// what happens with a volume made by another image, or a folder made by root:
/// the error of the system does not say it.
fn explained(error: io::Error, data: &Path) -> anyhow::Error {
    let denied = error.kind() == io::ErrorKind::PermissionDenied;
    let what = match std::fs::metadata(data) {
        Ok(folder) if denied => format!(
            "data folder {}: it belongs to account {}, and this program runs as account {}, which \
             cannot use it (see docs/MUSIQUE.md)",
            data.display(),
            folder.uid(),
            rustix::process::geteuid().as_raw(),
        ),
        Ok(_) | Err(_) => format!("data folder {}", data.display()),
    };
    anyhow::Error::new(error).context(what)
}

/// Where `yt-dlp` comes from.
enum Supply {
    /// Given by the admin, who also updates it.
    Fixed(PathBuf),
    /// Downloaded, then kept up to date (F550).
    Updated(Box<Updates>),
}

fn updates(yt_dlp: &Arc<YtDlp>, data: &Path) -> anyhow::Result<Updates> {
    let archive = ARCHIVE.context(
        "yt-dlp is not published for this kind of machine: give one with DISVOICE_MUSIC_YT_DLP",
    )?;
    let settings = UpdateSettings {
        folder: data.join("yt-dlp"),
        archive: archive.to_owned(),
        site: ReleaseSite::github()?,
        key: ReleaseKey::official()?,
        delays: UpdateDelays::default(),
    };
    Updates::open(Arc::clone(yt_dlp), settings).context("folder of yt-dlp")
}

async fn serve(link: Link, sounds: &Arc<Sounds<YtDlp>>, supply: Supply) -> anyhow::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    // What is already there once before the server is told anything, then the
    // rest beside it.
    let work = async {
        match supply {
            Supply::Fixed(path) => {
                let extractor = sounds.extractor();
                let installed = install(extractor, &path).await;
                let again = async {
                    if !installed {
                        install_again(extractor, &path).await;
                    }
                };
                tokio::join!(link.run(sounds), again).0
            }
            Supply::Updated(mut updates) => {
                updates.start().await;
                tokio::join!(link.run(sounds), updates.run()).0
            }
        }
    };
    tokio::select! {
        never = work => match never {},
        _ = terminate.recv() => {}
        interrupted = tokio::signal::ctrl_c() => interrupted?,
    }
    tracing::info!("stopped");
    Ok(())
}

/// Uses this `yt-dlp` if it runs.
async fn install(extractor: &YtDlp, path: &Path) -> bool {
    match extractor.install(path).await {
        Ok(version) => tracing::info!("yt-dlp {}, never updated", version.as_str()),
        Err(error) => {
            tracing::error!("{error}");
            return false;
        }
    }
    true
}

/// Tries this `yt-dlp` until it runs.
async fn install_again(extractor: &YtDlp, path: &Path) {
    loop {
        tokio::time::sleep(INSTALL_AGAIN).await;
        if install(extractor, path).await {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    /// The most detailed logs, whoever asks for them, have neither a message
    /// nor an address from the libraries of the network.
    #[test]
    fn the_libraries_of_the_network_stay_silent() {
        for asked in [
            "trace",
            "trace,hyper_util::client=trace,reqwest=trace",
            "hyper=trace,tokio_tungstenite::compat=trace,trace",
        ] {
            let mut log = tempfile::tempfile().unwrap();
            let writer = log.try_clone().unwrap();
            let logs = tracing_subscriber::fmt()
                .with_env_filter(filter(asked))
                .with_writer(move || -> File { writer.try_clone().unwrap() })
                .finish();
            tracing::subscriber::with_default(logs, || {
                tracing::trace!(target: "disvoice_music::update", "ours");
                tracing::trace!(target: "tungstenite::protocol", "a search");
                tracing::trace!(target: "tokio_tungstenite::compat", "a search");
                tracing::debug!(target: "hyper_util::client::legacy::connect", "an address");
                tracing::debug!(target: "hyper::proto", "an address");
                tracing::trace!(target: "reqwest::connect", "a link");
            });
            let mut written = String::new();
            io::Seek::rewind(&mut log).unwrap();
            io::Read::read_to_string(&mut log, &mut written).unwrap();
            assert!(written.contains("ours"), "{asked}: {written}");
            assert_eq!(written.lines().count(), 1, "{asked}: {written}");
        }
    }
}
