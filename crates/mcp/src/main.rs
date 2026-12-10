//! `disvoice-mcp` binary: an MCP server (stdio) that administers a Disvoice
//! server remotely, connected like a client with its own identity
//! (F85, F86). The tools come from `client-core::admin_tools`; this
//! binary only declares and relays them.
//!
//! Standard output is reserved for the MCP protocol: logs go to standard
//! error. The server password, if one is needed, is read from
//! `DISVOICE_SERVER_PASSWORD`, never from an argument.

mod init;
mod server;
mod session;

use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};
use disvoice_client_core::{ConnectRequest, ServerAddress};
use disvoice_protocol::{Nickname, ServerPassword};
use tracing_subscriber::EnvFilter;

/// Environment variable holding the server password.
const PASSWORD_VARIABLE: &str = "DISVOICE_SERVER_PASSWORD";

/// Serveur MCP d'administration d'un serveur Disvoice.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Dossier du MCP : son identité et l'empreinte épinglée du serveur,
    /// distincts de ceux du client.
    #[arg(long, global = true, env = "DISVOICE_MCP_DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Crée l'identité du MCP, épingle le certificat du serveur et affiche
    /// la clé publique à déclarer admin.
    Init(ServerArgs),
    /// Lance le serveur MCP sur l'entrée et la sortie standard.
    Serve(ServerArgs),
}

#[derive(Debug, clap::Args)]
struct ServerArgs {
    /// Adresse du serveur Disvoice : hôte, hôte:port, [ipv6]:port.
    address: String,
    /// Pseudo du MCP sur le serveur.
    #[arg(long, default_value = "disvoice-mcp")]
    nickname: String,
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
            .join("disvoice-mcp"),
    };
    match args.command {
        Command::Init(server) => init::run(&dir, connect_request(&server)?),
        Command::Serve(server) => server::run(&dir, connect_request(&server)?),
    }
}

/// Address, nickname and password (read from the environment).
fn connect_request(server: &ServerArgs) -> anyhow::Result<ConnectRequest> {
    let address: ServerAddress = server.address.parse().context("adresse invalide")?;
    let nickname = Nickname::new(server.nickname.as_str()).context("pseudo invalide")?;
    let password = match std::env::var(PASSWORD_VARIABLE) {
        Ok(text) if !text.is_empty() => Some(
            ServerPassword::new(text).with_context(|| format!("{PASSWORD_VARIABLE} invalide"))?,
        ),
        Ok(_) | Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{PASSWORD_VARIABLE} n'est pas de l'UTF-8")
        }
    };
    Ok(ConnectRequest {
        address,
        nickname,
        password,
    })
}
