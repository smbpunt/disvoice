//! Sous-commande `admin` : modération et réglages du serveur (F40, F41, F90),
//! réservés aux admins.

use std::path::Path;

use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use disvoice_client_core::Connection;
use disvoice_protocol::{BanDuration, BanSeconds, PublicKey, Role, ServerName, ServerPassword};

use crate::ServerArgs;
use crate::online::{id, with_connection};

/// Rôle saisi en ligne de commande.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum RoleArg {
    /// Membre.
    Member,
    /// Admin.
    Admin,
}

impl From<RoleArg> for Role {
    fn from(role: RoleArg) -> Self {
        match role {
            RoleArg::Member => Role::Member,
            RoleArg::Admin => Role::Admin,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum AdminCommand {
    /// Expulse un utilisateur connecté (il peut revenir).
    Kick {
        /// Identifiant de l'utilisateur (voir `channels list`).
        user: u64,
    },
    /// Bannit une identité, définitivement ou pour `--seconds` secondes (F41).
    Ban {
        /// Identifiant de l'utilisateur.
        user: u64,
        /// Durée du bannissement ; définitif si absent.
        #[arg(long)]
        seconds: Option<u64>,
    },
    /// Lève le bannissement d'une identité (F90).
    Unban {
        /// Clé publique de l'identité, en hexadécimal.
        public_key: String,
    },
    /// Promeut ou rétrograde un utilisateur.
    SetRole {
        /// Identifiant de l'utilisateur.
        user: u64,
        /// Nouveau rôle.
        role: RoleArg,
    },
    /// Renomme le serveur.
    SetServerName {
        /// Nouveau nom.
        name: String,
    },
    /// Change le mot de passe du serveur, ou le rend public avec `--public`.
    SetServerPassword {
        /// Nouveau mot de passe.
        #[arg(long, required_unless_present = "public", conflicts_with = "public")]
        new_password: Option<String>,
        /// Supprime le mot de passe : serveur public.
        #[arg(long)]
        public: bool,
    },
}

/// Exécute la sous-commande sur le serveur.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: AdminCommand) -> anyhow::Result<()> {
    with_connection(dir, server, |mut connection| async move {
        execute(&mut connection, command).await?;
        println!("Fait.");
        Ok(connection)
    })
}

async fn execute(connection: &mut Connection, command: AdminCommand) -> anyhow::Result<()> {
    match command {
        AdminCommand::Kick { user } => connection.kick(id(user)?).await?,
        AdminCommand::Ban { user, seconds } => {
            let duration = match seconds {
                Some(seconds) => BanDuration::Temporary {
                    seconds: BanSeconds::new(seconds).context("durée invalide")?,
                },
                None => BanDuration::Permanent,
            };
            connection.ban(id(user)?, duration).await?;
        }
        AdminCommand::Unban { public_key } => {
            let key = PublicKey::from_hex(&public_key).context("clé publique invalide")?;
            connection.unban(key).await?;
        }
        AdminCommand::SetRole { user, role } => connection.set_role(id(user)?, role.into()).await?,
        AdminCommand::SetServerName { name } => {
            let name = ServerName::new(name).context("nom invalide")?;
            connection.set_server_name(name).await?;
        }
        AdminCommand::SetServerPassword { new_password, .. } => {
            let password = new_password
                .map(ServerPassword::new)
                .transpose()
                .context("mot de passe invalide")?;
            connection.set_server_password(password).await?;
        }
    }
    Ok(())
}
