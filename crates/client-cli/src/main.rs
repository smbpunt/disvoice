//! Binaire `disvoice-cli` : client Disvoice sans interface.

mod admin;
mod channels;
mod chat;
mod config;
mod loadtest;
mod online;
mod screen;
mod synthetic;
mod voice;

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use disvoice_client_core::{
    ConnectError, ConnectRequest, Connection, Identity, IdentityOrigin, ImportMode, KnownServers,
    ServerAddress, connect,
};
use disvoice_protocol::{AdminToken, Nickname, ServerMessage, ServerPassword};

/// Client Disvoice en ligne de commande.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Dossier du client : identité et serveurs connus.
    #[arg(long, global = true, env = "DISVOICE_DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Se connecte à un serveur et affiche ses événements jusqu'à Ctrl+C.
    Connect(ServerArgs),
    /// Saisit le jeton admin affiché dans les logs du serveur (F42).
    RedeemAdminToken {
        #[command(flatten)]
        server: ServerArgs,
        /// Jeton de 32 caractères hexadécimaux.
        #[arg(long)]
        token: String,
    },
    /// Oublie l'empreinte du certificat d'un serveur (après un changement légitime).
    ForgetServer {
        /// Adresse du serveur (hôte:port).
        address: String,
    },
    /// Gère l'identité locale.
    #[command(subcommand)]
    Identity(IdentityCommand),
    /// Affiche le serveur ; gère catégories et canaux (admins).
    Channels {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: channels::ChannelCommand,
    },
    /// Chat : envoyer, modifier, supprimer, historique, écoute.
    Chat {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: chat::ChatCommand,
    },
    /// Modération et réglages du serveur (admins).
    Admin {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: admin::AdminCommand,
    },
    /// Configuration complète du serveur en TOML : lire, planifier,
    /// appliquer (admins).
    Config {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: config::ConfigCommand,
    },
    /// Rejoint un canal vocal, émet des trames Opus factices et compte
    /// celles reçues par locuteur.
    Voice(voice::VoiceArgs),
    /// Test de charge : N clients en vocal sur plusieurs canaux, locuteurs
    /// simultanés ; mesure pertes, délai de relais et mémoire du serveur.
    Loadtest(Box<loadtest::LoadtestArgs>),
}

#[derive(Debug, clap::Args)]
struct ServerArgs {
    /// Adresse du serveur : hôte, hôte:port, [ipv6]:port.
    address: String,
    /// Pseudo sur ce serveur.
    #[arg(long)]
    nickname: String,
    /// Mot de passe du serveur, s'il en demande un.
    #[arg(long, env = "DISVOICE_PASSWORD", hide_env_values = true)]
    password: Option<String>,
}

#[derive(Debug, Subcommand)]
enum IdentityCommand {
    /// Affiche la clé publique (à mettre dans `admins` côté serveur).
    Show,
    /// Exporte l'identité dans un fichier (F03).
    Export {
        /// Fichier de destination.
        file: PathBuf,
    },
    /// Importe une identité exportée (F03).
    Import {
        /// Fichier exporté.
        file: PathBuf,
        /// Remplace l'identité actuelle si elle est différente.
        #[arg(long)]
        replace: bool,
    },
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let dir = match args.data_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .context("dossier de données introuvable, utiliser --data-dir")?
            .join("disvoice"),
    };
    match args.command {
        Command::Identity(command) => identity_command(&dir, command),
        Command::ForgetServer { address } => forget_server(&dir, &address),
        Command::Connect(server) => run_online(&dir, &server, None),
        Command::Voice(args) => voice::run(&dir, args),
        Command::Loadtest(args) => loadtest::run(&dir, *args),
        Command::RedeemAdminToken { server, token } => {
            let token = AdminToken::from_hex(&token).context("jeton invalide")?;
            run_online(&dir, &server, Some(token))
        }
        Command::Channels { server, command } => channels::run(&dir, &server, command),
        Command::Chat { server, command } => chat::run(&dir, &server, command),
        Command::Admin { server, command } => admin::run(&dir, &server, command),
        Command::Config { server, command } => config::run(&dir, &server, command),
    }
}

fn load_identity(dir: &Path) -> anyhow::Result<Identity> {
    let (identity, origin) = Identity::load_or_create(dir).context("chargement de l'identité")?;
    if origin == IdentityOrigin::Created {
        println!("Nouvelle identité créée : {}", identity.public_key());
    }
    Ok(identity)
}

fn identity_command(dir: &Path, command: IdentityCommand) -> anyhow::Result<()> {
    match command {
        IdentityCommand::Show => {
            println!("{}", load_identity(dir)?.public_key());
        }
        IdentityCommand::Export { file } => {
            load_identity(dir)?
                .export_to(&file)
                .context("export de l'identité")?;
            println!(
                "Identité exportée dans {} (contient la clé secrète).",
                file.display()
            );
        }
        IdentityCommand::Import { file, replace } => {
            let mode = if replace {
                ImportMode::Replace
            } else {
                ImportMode::KeepExisting
            };
            let identity = Identity::import(&file, dir, mode).context("import de l'identité")?;
            println!("Identité importée : {}", identity.public_key());
        }
    }
    Ok(())
}

fn forget_server(dir: &Path, address: &str) -> anyhow::Result<()> {
    let address: ServerAddress = address.parse().context("adresse invalide")?;
    let mut known = KnownServers::load(dir)?;
    if known.forget(&address) {
        known.save()?;
        println!("Empreinte de {address} oubliée.");
    } else {
        println!("{address} n'était pas connu.");
    }
    Ok(())
}

/// Prépare identité et serveurs connus (fichiers, en synchrone), puis
/// lance la partie réseau dans un runtime Tokio.
fn run_online(dir: &Path, server: &ServerArgs, token: Option<AdminToken>) -> anyhow::Result<()> {
    let identity = load_identity(dir)?;
    let mut known = KnownServers::load(dir)?;
    let request = ConnectRequest {
        address: server.address.parse().context("adresse invalide")?,
        nickname: Nickname::new(server.nickname.as_str()).context("pseudo invalide")?,
        password: server
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("mot de passe invalide")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let mut connection = match connect(&request, &identity, &mut known).await {
            Ok(connection) => connection,
            Err(error) => return Err(explain(error, &request.address)),
        };
        print_welcome(&connection);
        if let Some(token) = token {
            let role = connection
                .redeem_admin_token(token)
                .await
                .context("jeton refusé")?;
            println!("Rôle désormais : {role:?}");
            connection.close().await?;
            return Ok(());
        }
        follow(&mut connection).await
    })
}

fn explain(error: ConnectError, address: &ServerAddress) -> anyhow::Error {
    if let ConnectError::CertificateChanged {
        expected,
        presented,
    } = &error
    {
        eprintln!("ATTENTION : le certificat de {address} a changé depuis la première connexion.");
        eprintln!("  empreinte épinglée : {expected}");
        eprintln!("  empreinte présentée : {presented}");
        eprintln!("Quelqu'un usurpe peut-être ce serveur. Si le changement est légitime");
        eprintln!("(serveur réinstallé), vérifier l'empreinte auprès de l'admin puis lancer :");
        eprintln!("  disvoice-cli forget-server {address}");
    }
    anyhow::Error::new(error).context(format!("connexion à {address}"))
}

fn print_welcome(connection: &Connection) {
    let welcome = connection.welcome();
    println!(
        "Connecté à « {} » (empreinte {})",
        welcome.server.name,
        connection.certificate_fingerprint()
    );
    println!("Utilisateur {} — rôle {:?}", welcome.user_id, welcome.role);
    for channel in &welcome.server.channels {
        let category = channel
            .category_id
            .and_then(|id| welcome.server.categories.iter().find(|c| c.id == id))
            .map_or("—", |c| c.name.as_str());
        println!("  [{category}] {} ({:?})", channel.name, channel.kind);
    }
}

/// Affiche les messages du serveur jusqu'à Ctrl+C ou la fermeture.
async fn follow(connection: &mut Connection) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("Déconnexion.");
                return Ok(());
            }
            message = connection.next_message() => {
                let message = message.context("connexion interrompue")?;
                println!("{}", serde_json::to_string(&message)?);
                if let ServerMessage::Disconnected { reason } = message {
                    bail!("déconnecté par le serveur : {reason:?}");
                }
            }
        }
    }
}
