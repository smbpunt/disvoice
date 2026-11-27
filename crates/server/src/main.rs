//! Binaire `disvoice-server`.

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::Parser;
use disvoice_server::{Config, DEFAULT_CONFIG, ServerOptions};

/// Serveur vocal Disvoice.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Fichier de configuration TOML ; créé avec les valeurs par défaut s'il n'existe pas.
    #[arg(long, default_value = "disvoice.toml")]
    config: PathBuf,
    /// Dossier de données : base SQLite et certificat TLS.
    #[arg(long, default_value = "data")]
    data_dir: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args = Args::parse();
    let config = load_config(&args.config)?;
    let server = disvoice_server::start(ServerOptions::new(config, args.data_dir))
        .await
        .context("démarrage du serveur")?;
    tokio::signal::ctrl_c()
        .await
        .context("attente du signal d'arrêt")?;
    tracing::info!("arrêt demandé");
    server.shutdown().await;
    Ok(())
}

/// Lit la configuration ; écrit le fichier par défaut commenté s'il manque.
fn load_config(path: &Path) -> anyhow::Result<Config> {
    if !path.exists() {
        std::fs::write(path, DEFAULT_CONFIG)
            .with_context(|| format!("écriture de {}", path.display()))?;
        tracing::info!("configuration par défaut écrite dans {}", path.display());
    }
    Config::load(path).with_context(|| format!("lecture de {}", path.display()))
}
