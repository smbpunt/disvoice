//! Binaire `disvoice-server`.

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use disvoice_protocol::ServerPassword;
use disvoice_server::{PublicAudioAddress, ServerOptions};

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
}

/// Variable du mot de passe d'un serveur neuf (F78).
const INITIAL_PASSWORD: &str = "DISVOICE_INITIAL_PASSWORD";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        // Pas de codes couleur dans un fichier ou dans `docker logs`.
        .with_ansi(std::io::stdout().is_terminal())
        .init();
    let args = Args::parse();
    let mut options = ServerOptions::mirrored(args.config, args.data_dir);
    options.public_audio_address = args.public_audio_address;
    // Utilisé par le serveur seulement si la base est vide.
    options.initial_password = initial_password()?;
    let runtime = tokio::runtime::Runtime::new().context("démarrage du runtime")?;
    runtime.block_on(run(options))
}

/// Mot de passe initial, s'il est défini et non vide.
fn initial_password() -> anyhow::Result<Option<ServerPassword>> {
    match std::env::var(INITIAL_PASSWORD) {
        Ok(text) if text.is_empty() => Ok(None),
        Ok(text) => ServerPassword::new(text)
            .map(Some)
            .with_context(|| format!("{INITIAL_PASSWORD} invalide")),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{INITIAL_PASSWORD} n'est pas du texte UTF-8")
        }
    }
}

async fn run(options: ServerOptions) -> anyhow::Result<()> {
    let server = disvoice_server::start(options)
        .await
        .context("démarrage du serveur")?;
    stop_requested().await?;
    tracing::info!("arrêt demandé");
    server.shutdown().await;
    tracing::info!("serveur arrêté");
    Ok(())
}

/// Attend Ctrl+C ou, sous Unix, SIGTERM (envoyé par `docker stop`).
#[cfg(unix)]
async fn stop_requested() -> anyhow::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate()).context("écoute de SIGTERM")?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result.context("attente de Ctrl+C"),
        _ = terminate.recv() => Ok(()),
    }
}

/// Attend Ctrl+C.
#[cfg(not(unix))]
async fn stop_requested() -> anyhow::Result<()> {
    tokio::signal::ctrl_c()
        .await
        .context("attente du signal d'arrêt")
}
