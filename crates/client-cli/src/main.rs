//! `disvoice-cli` binary: headless Disvoice client.

mod admin;
mod agreement;
mod channels;
mod chat;
mod config;
mod conversations;
mod loadtest;
mod online;
mod playback;
mod profile;
mod roles;
mod screen;
mod synthetic;
mod voice;

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use disvoice_client_core::{
    ConnectError, ConnectRequest, Connection, Identity, IdentityOrigin, ImportMode, KnownServers,
    ServerAddress, ServerState, connect,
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
    Connect {
        #[command(flatten)]
        server: ServerArgs,
        /// Statut de la session (F285) ; « en ligne » si absent.
        #[arg(long, value_enum, default_value = "online")]
        status: profile::StatusArg,
    },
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
    /// Rôles du serveur : les afficher, les changer, les donner.
    Roles {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: roles::RoleCommand,
    },
    /// Son propre profil sur ce serveur : pseudo.
    Profile {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: profile::ProfileCommand,
    },
    /// Configuration complète du serveur en TOML : lire, planifier,
    /// appliquer (admins).
    Config {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: config::ConfigCommand,
    },
    /// Lance une vidéo YouTube dans un canal vocal et contrôle la lecture.
    Playback {
        #[command(flatten)]
        server: ServerArgs,
        #[command(subcommand)]
        command: playback::PlaybackCommand,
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
            .context("data directory not found, use --data-dir")?
            .join("disvoice"),
    };
    match args.command {
        Command::Identity(command) => identity_command(&dir, command),
        Command::ForgetServer { address } => forget_server(&dir, &address),
        Command::Connect { server, status } => run_online(&dir, &server, Online::Follow(status)),
        Command::Voice(args) => voice::run(&dir, args),
        Command::Loadtest(args) => loadtest::run(&dir, *args),
        Command::RedeemAdminToken { server, token } => {
            let token = AdminToken::from_hex(&token).context("invalid token")?;
            run_online(&dir, &server, Online::Redeem(token))
        }
        Command::Channels { server, command } => channels::run(&dir, &server, command),
        Command::Chat { server, command } => chat::run(&dir, &server, command),
        Command::Admin { server, command } => admin::run(&dir, &server, command),
        Command::Roles { server, command } => roles::run(&dir, &server, command),
        Command::Config { server, command } => config::run(&dir, &server, command),
        Command::Profile { server, command } => profile::run(&dir, &server, command),
        Command::Playback { server, command } => playback::run(&dir, &server, command),
    }
}

fn load_identity(dir: &Path) -> anyhow::Result<Identity> {
    let (identity, origin) = Identity::load_or_create(dir).context("loading identity")?;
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
                .context("exporting identity")?;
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
            let identity = Identity::import(&file, dir, mode).context("importing identity")?;
            println!("Identité importée : {}", identity.public_key());
        }
    }
    Ok(())
}

fn forget_server(dir: &Path, address: &str) -> anyhow::Result<()> {
    let address: ServerAddress = address.parse().context("invalid address")?;
    let mut known = KnownServers::load(dir)?;
    if known.forget(&address) {
        known.save()?;
        println!("Empreinte de {address} oubliée.");
    } else {
        println!("{address} n'était pas connu.");
    }
    Ok(())
}

/// What a long connection does once connected.
enum Online {
    /// Prints the events with this status, until Ctrl+C.
    Follow(profile::StatusArg),
    /// Redeems an admin token, then leaves.
    Redeem(AdminToken),
}

/// Loads identity and known servers (files, synchronously), then runs the
/// network part in a Tokio runtime.
fn run_online(dir: &Path, server: &ServerArgs, then: Online) -> anyhow::Result<()> {
    let identity = load_identity(dir)?;
    let mut known = KnownServers::load(dir)?;
    let request = ConnectRequest {
        address: server.address.parse().context("invalid address")?,
        nickname: Nickname::new(server.nickname.as_str()).context("invalid nickname")?,
        password: server
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("invalid password")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let mut connection = match connect(&request, &identity, &mut known).await {
            Ok(connection) => connection,
            Err(error) => return Err(explain(error, &request.address)),
        };
        print_welcome(&connection);
        match then {
            Online::Redeem(token) => {
                let role = connection
                    .redeem_admin_token(token)
                    .await
                    .context("token rejected")?;
                println!("Rôle désormais : {role:?}");
                connection.close().await?;
                Ok(())
            }
            Online::Follow(status) => {
                let mut state = ServerState::from_welcome(connection.welcome());
                for message in profile::send_status(&mut connection, status).await? {
                    print_event(&mut state, message)?;
                }
                follow(&mut connection, &mut state).await
            }
        }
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
    anyhow::Error::new(error).context(format!("connecting to {address}"))
}

fn print_welcome(connection: &Connection) {
    let welcome = connection.welcome();
    println!(
        "Connecté à « {} » (empreinte {})",
        welcome.server.name,
        connection.certificate_fingerprint()
    );
    println!(
        "Utilisateur {} — rôle {:?}",
        welcome.user_id,
        welcome.role()
    );
    for channel in &welcome.server.channels {
        let category = channel
            .category_id
            .and_then(|id| welcome.server.categories.iter().find(|c| c.id == id))
            .map_or("—", |c| c.name.as_str());
        println!("  [{category}] {} ({:?})", channel.name, channel.kind);
    }
}

/// Prints server messages until Ctrl+C or close; nothing of a
/// conversation (F371).
async fn follow(connection: &mut Connection, state: &mut ServerState) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("Déconnexion.");
                return Ok(());
            }
            message = connection.next_message() => {
                let message = message.context("connection interrupted")?;
                let ended = if let ServerMessage::Disconnected { reason } = &message {
                    Some(*reason)
                } else {
                    None
                };
                print_event(state, message)?;
                if let Some(reason) = ended {
                    bail!("disconnected by the server: {reason:?}");
                }
            }
        }
    }
}

/// Prints a server message as JSON, without what it says of the
/// conversations; `state` follows the layout.
fn print_event(state: &mut ServerState, message: ServerMessage) -> anyhow::Result<()> {
    state.apply(&message);
    if let Some(message) = conversations::shown(message, state.channels()) {
        match serde_json::to_string(&message) {
            Ok(text) => println!("{text}"),
            // It holds something of a newer version, which has no name here.
            Err(_) => println!("{message:?}"),
        }
    }
    Ok(())
}
