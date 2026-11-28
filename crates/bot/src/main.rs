//! Binaire `disvoice-bot` : bot LLM administrateur d'un serveur Disvoice
//! (F91 à F98), connecté comme un client avec sa propre identité.
//!
//! Configuration dans un fichier TOML (`--config`), clé API dans
//! `DISVOICE_BOT_API_KEY`, mot de passe du serveur éventuel dans
//! `DISVOICE_SERVER_PASSWORD` ; les secrets ne sont jamais en argument ni
//! dans un fichier. Journaux sur la sortie d'erreur.

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::{Parser, Subcommand};
use disvoice_bot::config::{API_KEY_VARIABLE, ApiKey, BotConfig, ProviderKind};
use disvoice_bot::llm::{AnthropicProvider, HttpSettings, OpenAiProvider, ProviderSettings};
use disvoice_bot::{BotSetup, init, load, run};
use disvoice_client_core::ConnectRequest;
use disvoice_protocol::ServerPassword;
use tracing_subscriber::EnvFilter;

/// Variable d'environnement du mot de passe du serveur.
const PASSWORD_VARIABLE: &str = "DISVOICE_SERVER_PASSWORD";

/// Bot LLM d'administration d'un serveur Disvoice.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Dossier du bot : son identité et l'empreinte épinglée du serveur,
    /// distincts de ceux du client et du MCP.
    #[arg(long, global = true, env = "DISVOICE_BOT_DIR")]
    data_dir: Option<PathBuf>,
    /// Fichier de configuration du bot.
    #[arg(
        long,
        global = true,
        env = "DISVOICE_BOT_CONFIG",
        default_value = "disvoice-bot.toml"
    )]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Crée l'identité du bot, épingle le certificat du serveur et affiche
    /// la clé publique à déclarer admin.
    Init,
    /// Lance le bot.
    Run,
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let args = Args::parse();
    let dir = match args.data_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .context("dossier de données introuvable, utiliser --data-dir")?
            .join("disvoice-bot"),
    };
    let config = read_config(&args.config)?;
    let request = ConnectRequest {
        address: config.address.clone(),
        nickname: config.nickname.clone(),
        password: password()?,
    };
    match args.command {
        Command::Init => init(&dir, &request),
        Command::Run => serve(&dir, config, request),
    }
}

fn read_config(path: &Path) -> anyhow::Result<BotConfig> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("lecture de la configuration {}", path.display()))?;
    BotConfig::parse(&text).with_context(|| format!("configuration {}", path.display()))
}

fn password() -> anyhow::Result<Option<ServerPassword>> {
    match std::env::var(PASSWORD_VARIABLE) {
        Ok(text) if !text.is_empty() => {
            Ok(Some(ServerPassword::new(text).with_context(|| {
                format!("{PASSWORD_VARIABLE} invalide")
            })?))
        }
        Ok(_) | Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{PASSWORD_VARIABLE} n'est pas de l'UTF-8")
        }
    }
}

fn serve(dir: &Path, config: BotConfig, request: ConnectRequest) -> anyhow::Result<()> {
    let (identity, known) = load(dir, &request)?;
    let api_key = ApiKey::from_env()?;
    if config.llm.provider == ProviderKind::Anthropic && api_key.is_none() {
        anyhow::bail!("clé API absente : la mettre dans {API_KEY_VARIABLE}");
    }
    tracing::info!(
        "disvoice-bot : serveur {}, canal {}, fournisseur {:?}, modèle {}",
        config.address,
        config.channel,
        config.llm.provider,
        config.llm.model
    );
    let setup = BotSetup {
        identity,
        known,
        request,
        channel: config.channel,
        limits: config.limits,
        api_key: api_key.clone(),
    };
    let settings = ProviderSettings {
        http: HttpSettings {
            url: config.llm.url,
            api_key,
        },
        model: config.llm.model,
        max_tokens: config.llm.max_tokens,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        match config.llm.provider {
            ProviderKind::Anthropic => run(setup, AnthropicProvider::new(settings)?, stop()).await,
            ProviderKind::OpenAi => run(setup, OpenAiProvider::new(settings)?, stop()).await,
        }
    })
}

/// Ctrl-C, ou SIGTERM (`docker stop`) sous Unix.
async fn stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                tracing::warn!("SIGTERM non écouté : {error}");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    tracing::info!("arrêt demandé");
}
