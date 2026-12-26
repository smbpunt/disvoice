//! `disvoice-music` binary: the music program of a Disvoice server (F545).
//!
//! Its logs say what it does, never what is asked: no text of a search, no
//! link, no address. Its public key, to declare on the server, is said at
//! each start.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use disvoice_music::link::{Delays, Link};
use disvoice_music::ytdlp::{RunLimits, YtDlp, YtDlpSettings, limits};
use disvoice_music::{CompanionKey, Engine, ServerAddress};
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

/// Time before a `yt-dlp` that did not run is tried again: a machine that
/// has just started can be too slow for it.
const INSTALL_AGAIN: Duration = Duration::from_secs(60);

/// Music program of a Disvoice server: runs yt-dlp for its voice channels.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Address of the Disvoice server: host, host:port or [ipv6]:port.
    #[arg(long, env = "DISVOICE_MUSIC_SERVER")]
    server: ServerAddress,
    /// Folder of the program: its key and its temporary files.
    #[arg(long, env = "DISVOICE_MUSIC_DATA_DIR")]
    data_dir: PathBuf,
    /// Executable of yt-dlp: the standalone one of its project, not the
    /// script that needs Python.
    #[arg(long, env = "DISVOICE_MUSIC_YT_DLP")]
    yt_dlp: Option<PathBuf>,
    /// JavaScript engine for yt-dlp, used only when it fails without one:
    /// deno:/path or quickjs:/path.
    #[arg(long, env = "DISVOICE_MUSIC_JS_ENGINE")]
    js_engine: Option<Engine>,
}

fn main() -> ExitCode {
    // Before anything else: this process is about to become `yt-dlp`.
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().as_deref() == Some(OsStr::new(limits::LAUNCHER_ARGUMENT)) {
        eprintln!("not started: {}", limits::launch(arguments));
        return ExitCode::FAILURE;
    }
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_ansi(false)
        .with_env_filter(filter())
        .init();
    match start(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// `RUST_LOG`, or `info`. The WebSocket library writes every message in its
/// detailed logs, searches included: kept out whatever is asked.
fn filter() -> EnvFilter {
    let asked = std::env::var(EnvFilter::DEFAULT_ENV).unwrap_or_default();
    let kept: Vec<&str> = asked
        .split(',')
        .filter(|directive| !directive.contains("tungstenite"))
        .collect();
    let filter = match kept.join(",") {
        nothing if nothing.is_empty() => "info".into(),
        kept => EnvFilter::try_new(kept).unwrap_or_else(|_| "info".into()),
    };
    ["tungstenite=warn", "tokio_tungstenite=warn"]
        .into_iter()
        .filter_map(|directive| directive.parse().ok())
        .fold(filter, EnvFilter::add_directive)
}

fn start(args: Args) -> anyhow::Result<()> {
    let data = std::path::absolute(&args.data_dir).context("data folder")?;
    let work = data.join("work");
    prepare(&data, &work).with_context(|| format!("data folder {}", data.display()))?;
    let key = CompanionKey::load_or_create(&data)?;
    tracing::info!(
        "key of this program, for the server file, section [playback]: companion_key = \"{}\"",
        key.public_key().to_hex()
    );
    let settings = YtDlpSettings {
        launcher: std::env::current_exe().context("path of this program")?,
        work,
        engine: args.js_engine,
        limits: RunLimits::default(),
    };
    let yt_dlp = args.yt_dlp.map(std::path::absolute).transpose()?;
    let link = Link {
        address: args.server,
        key,
        delays: Delays::default(),
    };
    tokio::runtime::Runtime::new()?.block_on(serve(link, settings, yt_dlp))
}

async fn serve(link: Link, settings: YtDlpSettings, yt_dlp: Option<PathBuf>) -> anyhow::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let extractor = Arc::new(YtDlp::new(settings));
    let work = async {
        let mut wanted = yt_dlp.as_deref();
        if wanted.is_none() {
            tracing::error!("no yt-dlp: nothing can be found");
        }
        // Once before the server is told anything, then beside it.
        if let Some(path) = wanted
            && install(&extractor, path).await
        {
            wanted = None;
        }
        let again = async {
            while let Some(path) = wanted {
                tokio::time::sleep(INSTALL_AGAIN).await;
                if install(&extractor, path).await {
                    wanted = None;
                }
            }
        };
        let (never, ()) = tokio::join!(link.run(&extractor), again);
        never
    };
    tokio::select! {
        never = work => match never {},
        _ = terminate.recv() => {}
        interrupted = tokio::signal::ctrl_c() => interrupted?,
    }
    // What still runs is killed with the runtime.
    tracing::info!("stopped");
    Ok(())
}

/// Uses this `yt-dlp` if it runs.
async fn install(extractor: &YtDlp, path: &Path) -> bool {
    match extractor.install(path).await {
        Ok(version) => tracing::info!("yt-dlp {}", version.as_str()),
        Err(error) => {
            tracing::error!("{error}");
            return false;
        }
    }
    true
}

/// Makes the private folders, and empties the one of the runs: a program
/// killed in the middle leaves files there.
fn prepare(data: &Path, work: &Path) -> io::Result<()> {
    let mut private = fs::DirBuilder::new();
    private.recursive(true).mode(0o700).create(data)?;
    match fs::remove_dir_all(work) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    private.create(work)
}
