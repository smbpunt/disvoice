//! `disvoice-server` binary.

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use disvoice_protocol::{QuotaBytes, ServerPassword};
use disvoice_server::{
    PublicAudioAddress, ServerOptions, TOTAL_QUOTA_VARIABLE, parse_total_quota_mb,
};

/// Serveur vocal Disvoice.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Fichier de configuration TOML, miroir vivant de l'état du serveur :
    /// relu à chaud, réécrit après chaque changement fait depuis un client.
    /// Absent au premier démarrage, le fichier par défaut commenté y est écrit.
    #[arg(long, env = "DISVOICE_CONFIG", default_value = "disvoice.toml")]
    config: PathBuf,
    /// Dossier de données : base SQLite, certificat TLS, sauvegardes.
    #[arg(long, env = "DISVOICE_DATA_DIR", default_value = "data")]
    data_dir: PathBuf,
    /// Adresse audio annoncée aux clients (IP ou IP:port), quand le serveur
    /// est derrière un NAT ou dans un conteneur ; l'emporte sur
    /// `public_audio_address` du fichier de configuration.
    #[arg(long, env = "DISVOICE_PUBLIC_AUDIO_ADDRESS")]
    public_audio_address: Option<PublicAudioAddress>,
    /// Quota total des fichiers, en Mio (entier ou décimal), imposé par
    /// l'environnement : l'emporte sur le fichier et la base, et ne se change
    /// plus ni depuis un client ni par le fichier. Valeur invalide : le
    /// serveur ne démarre pas.
    #[arg(
        long = "total-quota-mb",
        env = TOTAL_QUOTA_VARIABLE,
        value_parser = parse_total_quota_mb
    )]
    total_quota: Option<QuotaBytes>,
}

// T140 prototype (proto/v1.9 only): the outbound loading code of the
// `fetch_probe` example, linked into the binary to weigh its dependencies.
#[allow(dead_code, unused_imports)]
#[path = "../examples/fetch_probe/net.rs"]
mod net;
#[allow(dead_code, unused_imports)]
#[path = "../examples/fetch_probe/page.rs"]
mod page;
#[allow(dead_code, unused_imports)]
#[path = "../examples/fetch_probe/picture.rs"]
mod picture;
#[allow(dead_code, unused_imports)]
#[path = "../examples/fetch_probe/rule.rs"]
mod rule;

/// T140 prototype: loads a link, reads the page, makes the thumbnail.
fn proto_fetch(link: &str) -> anyhow::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let client = net::Client {
            resolve: net::SystemResolver,
            connect: net::TcpConnector,
            tls: net::webpki_tls(),
            own: vec![],
            keep_truncated: false,
        };
        match client.load(link, net::PAGE_LIMIT, net::LOAD_TIME).await {
            Ok(f) => {
                let p = page::parse(&f.body, f.content_type.as_deref());
                println!("{p:?}");
                if let Ok(t) = picture::thumbnail(&f.body, 128 << 20) {
                    println!("{} bytes", t.bytes.len());
                }
            }
            Err(e) => println!("{e:?}"),
        }
    });
    Ok(())
}

/// Variable holding the password of a new server (F78).
const INITIAL_PASSWORD: &str = "DISVOICE_INITIAL_PASSWORD";

fn main() -> anyhow::Result<()> {
    if let Ok(link) = std::env::var("DISVOICE_PROTO_FETCH") {
        return proto_fetch(&link);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        // No color codes in a file or in `docker logs`.
        .with_ansi(std::io::stdout().is_terminal())
        .init();
    let args = Args::parse();
    let mut options = ServerOptions::mirrored(args.config, args.data_dir);
    options.public_audio_address = args.public_audio_address;
    options.total_quota = args.total_quota;
    // Used by the server only if the database is empty.
    options.initial_password = initial_password()?;
    let runtime = tokio::runtime::Runtime::new().context("starting the runtime")?;
    runtime.block_on(run(options))
}

/// Initial password, if it is defined and non-empty.
fn initial_password() -> anyhow::Result<Option<ServerPassword>> {
    match std::env::var(INITIAL_PASSWORD) {
        Ok(text) if text.is_empty() => Ok(None),
        Ok(text) => ServerPassword::new(text)
            .map(Some)
            .with_context(|| format!("{INITIAL_PASSWORD} invalid")),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{INITIAL_PASSWORD} is not UTF-8 text")
        }
    }
}

async fn run(options: ServerOptions) -> anyhow::Result<()> {
    let server = disvoice_server::start(options)
        .await
        .context("starting the server")?;
    stop_requested().await?;
    tracing::info!("shutdown requested");
    server.shutdown().await;
    tracing::info!("server stopped");
    Ok(())
}

/// Waits for Ctrl+C or, on Unix, SIGTERM (sent by `docker stop`).
#[cfg(unix)]
async fn stop_requested() -> anyhow::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate()).context("listening for SIGTERM")?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result.context("waiting for Ctrl+C"),
        _ = terminate.recv() => Ok(()),
    }
}

/// Waits for Ctrl+C.
#[cfg(not(unix))]
async fn stop_requested() -> anyhow::Result<()> {
    tokio::signal::ctrl_c()
        .await
        .context("waiting for the shutdown signal")
}
