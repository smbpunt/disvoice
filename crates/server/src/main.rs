//! Binaire `disvoice-server`.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::Parser;
use disvoice_server::{Config, DEFAULT_CONFIG, PublicAudioAddress, ServerOptions};

/// Serveur vocal Disvoice.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Fichier de configuration TOML ; créé avec les valeurs par défaut s'il n'existe pas.
    #[arg(long, env = "DISVOICE_CONFIG", default_value = "disvoice.toml")]
    config: PathBuf,
    /// Dossier de données : base SQLite et certificat TLS.
    #[arg(long, env = "DISVOICE_DATA_DIR", default_value = "data")]
    data_dir: PathBuf,
    /// Adresse audio annoncée aux clients (IP ou IP:port), quand le serveur
    /// est derrière un NAT ou dans un conteneur ; l'emporte sur
    /// `public_audio_address` du fichier de configuration.
    #[arg(long, env = "DISVOICE_PUBLIC_AUDIO_ADDRESS")]
    public_audio_address: Option<PublicAudioAddress>,
}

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
    // Fichiers lus avant de démarrer le runtime : rien de bloquant dans une tâche.
    let mut config = load_config(&args.config)?;
    if let Some(public) = args.public_audio_address {
        config.network.public_audio_address = Some(public);
    }
    let runtime = tokio::runtime::Runtime::new().context("démarrage du runtime")?;
    runtime.block_on(run(config, args.data_dir))
}

async fn run(config: Config, data_dir: PathBuf) -> anyhow::Result<()> {
    let server = disvoice_server::start(ServerOptions::new(config, data_dir))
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

/// Lit la configuration ; écrit le fichier par défaut commenté s'il manque.
fn load_config(path: &Path) -> anyhow::Result<Config> {
    if !path.exists() {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("création de {}", parent.display()))?;
        }
        std::fs::write(path, DEFAULT_CONFIG)
            .with_context(|| format!("écriture de {}", path.display()))?;
        tracing::info!("configuration par défaut écrite dans {}", path.display());
    }
    Config::load(path).with_context(|| format!("lecture de {}", path.display()))
}
