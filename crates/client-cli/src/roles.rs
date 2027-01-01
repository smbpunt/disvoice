//! `roles` subcommand (F592–F596): the roles of the server, and who has them.
//! A role is given by its name; the server checks who may do what.

use std::path::Path;

use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ClientMessage, Position, RightState, RoleColor, RoleId, RoleKind, RoleName, RoleRequest,
    ServerRight,
};

use crate::ServerArgs;
use crate::agreement::{Agreement, ask_agreeing};
use crate::online::{ask, id, with_connection};

#[derive(Debug, Subcommand)]
pub(crate) enum RoleCommand {
    /// Affiche les rôles, du plus haut au plus bas.
    List,
    /// Crée un rôle.
    Create {
        /// Nom du rôle.
        name: String,
        /// Couleur.
        #[arg(long, value_enum, default_value = "gray")]
        color: ColorArg,
        /// Rôle dont il a aussi les droits ; « Tout le monde » si absent.
        #[arg(long)]
        parent: Option<String>,
    },
    /// Renomme un rôle.
    Rename {
        /// Nom du rôle.
        role: String,
        /// Nouveau nom.
        name: String,
    },
    /// Change la couleur d'un rôle.
    SetColor {
        /// Nom du rôle.
        role: String,
        /// Couleur.
        color: ColorArg,
    },
    /// Déplace un rôle dans l'ordre.
    Move {
        /// Nom du rôle.
        role: String,
        /// Nouvelle position parmi les rôles créés (0 = le plus haut).
        position: u32,
    },
    /// Change le rôle dont un rôle a aussi les droits.
    SetParent {
        /// Nom du rôle.
        role: String,
        /// Nom du nouveau parent.
        parent: String,
        #[command(flatten)]
        agreement: Agreement,
    },
    /// Donne un droit à un rôle.
    Allow {
        /// Nom du rôle.
        role: String,
        /// Droit sur le serveur.
        right: RightArg,
    },
    /// Retire un droit à un rôle.
    Disallow {
        /// Nom du rôle.
        role: String,
        /// Droit sur le serveur.
        right: RightArg,
    },
    /// Supprime un rôle : ceux qui l'ont le perdent.
    Delete {
        /// Nom du rôle.
        role: String,
        #[command(flatten)]
        agreement: Agreement,
    },
    /// Donne un rôle à un membre.
    Grant {
        /// Nom du rôle.
        role: String,
        /// Identifiant du membre (voir `channels list`).
        user: u64,
    },
    /// Retire un rôle à un membre.
    Revoke {
        /// Nom du rôle.
        role: String,
        /// Identifiant du membre.
        user: u64,
    },
}

/// Color of a role, as an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ColorArg {
    /// Blanc.
    White,
    /// Bleu.
    Blue,
    /// Vert.
    Green,
    /// Violet.
    Purple,
    /// Rose.
    Pink,
    /// Orange.
    Orange,
    /// Turquoise.
    Turquoise,
    /// Jaune.
    Yellow,
    /// Gris.
    Gray,
}

impl From<ColorArg> for RoleColor {
    fn from(color: ColorArg) -> Self {
        match color {
            ColorArg::White => Self::White,
            ColorArg::Blue => Self::Blue,
            ColorArg::Green => Self::Green,
            ColorArg::Purple => Self::Purple,
            ColorArg::Pink => Self::Pink,
            ColorArg::Orange => Self::Orange,
            ColorArg::Turquoise => Self::Turquoise,
            ColorArg::Yellow => Self::Yellow,
            ColorArg::Gray => Self::Gray,
        }
    }
}

/// Right on the server, as an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum RightArg {
    /// Gérer les canaux.
    ManageChannels,
    /// Modérer les messages.
    ModerateMessages,
    /// Modérer le vocal.
    ModerateVoice,
    /// Gérer les membres.
    ManageMembers,
    /// Donner des rôles.
    GiveRoles,
    /// Gérer les GIF.
    ManageGifs,
    /// Voir les membres et leur écrire.
    SeeMembers,
}

impl From<RightArg> for ServerRight {
    fn from(right: RightArg) -> Self {
        match right {
            RightArg::ManageChannels => Self::ManageChannels,
            RightArg::ModerateMessages => Self::ModerateMessages,
            RightArg::ModerateVoice => Self::ModerateVoice,
            RightArg::ManageMembers => Self::ManageMembers,
            RightArg::GiveRoles => Self::GiveRoles,
            RightArg::ManageGifs => Self::ManageGifs,
            RightArg::SeeMembers => Self::SeeMembers,
        }
    }
}

/// Runs the subcommand on the server.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: RoleCommand) -> anyhow::Result<()> {
    with_connection(dir, server, |mut connection| async move {
        if let RoleCommand::List = command {
            print_roles(&connection);
        } else {
            execute(&mut connection, command).await?;
            println!("Fait.");
        }
        Ok(connection)
    })
}

async fn execute(connection: &mut Connection, command: RoleCommand) -> anyhow::Result<()> {
    let request = match command {
        RoleCommand::List => return Ok(()),
        RoleCommand::SetParent {
            role,
            parent,
            agreement,
        } => {
            let (role_id, parent_id) = (named(connection, &role)?, named(connection, &parent)?);
            let request = |confirmed| {
                ClientMessage::Roles(RoleRequest::SetRoleParent {
                    role_id,
                    parent_id,
                    confirmed,
                })
            };
            return ask_agreeing(connection, request, &agreement).await;
        }
        RoleCommand::Delete { role, agreement } => {
            let role_id = named(connection, &role)?;
            let request =
                |confirmed| ClientMessage::Roles(RoleRequest::DeleteRole { role_id, confirmed });
            return ask_agreeing(connection, request, &agreement).await;
        }
        RoleCommand::Create {
            name,
            color,
            parent,
        } => RoleRequest::CreateRole {
            name: role_name(&name)?,
            color: color.into(),
            parent_id: match parent {
                Some(parent) => named(connection, &parent)?,
                None => everyone(connection)?,
            },
        },
        RoleCommand::Rename { role, name } => RoleRequest::RenameRole {
            role_id: named(connection, &role)?,
            name: role_name(&name)?,
        },
        RoleCommand::SetColor { role, color } => RoleRequest::SetRoleColor {
            role_id: named(connection, &role)?,
            color: color.into(),
        },
        RoleCommand::Move { role, position } => RoleRequest::MoveRole {
            role_id: named(connection, &role)?,
            position: Position(position),
        },
        RoleCommand::Allow { role, right } => RoleRequest::SetRoleRight {
            role_id: named(connection, &role)?,
            right: right.into(),
            state: RightState::Given,
        },
        RoleCommand::Disallow { role, right } => RoleRequest::SetRoleRight {
            role_id: named(connection, &role)?,
            right: right.into(),
            state: RightState::NotGiven,
        },
        RoleCommand::Grant { role, user } => RoleRequest::GrantRole {
            user_id: id(user)?,
            role_id: named(connection, &role)?,
        },
        RoleCommand::Revoke { role, user } => RoleRequest::RevokeRole {
            user_id: id(user)?,
            role_id: named(connection, &role)?,
        },
    };
    ask(connection, ClientMessage::Roles(request)).await?;
    Ok(())
}

fn role_name(name: &str) -> anyhow::Result<RoleName> {
    RoleName::new(name).context("invalid role name")
}

/// The role of this name, whatever its case.
fn named(connection: &Connection, name: &str) -> anyhow::Result<RoleId> {
    let key = role_name(name)?.key();
    let mut roles = connection.welcome().server.roles.list.as_slice().iter();
    let role = roles.find(|role| role.name.key() == key);
    Ok(role.with_context(|| format!("no role named {name:?}"))?.id)
}

fn everyone(connection: &Connection) -> anyhow::Result<RoleId> {
    let mut roles = connection.welcome().server.roles.list.as_slice().iter();
    let role = roles.find(|role| role.kind == RoleKind::Everyone);
    Ok(role.context("no role for everybody")?.id)
}

fn print_roles(connection: &Connection) {
    for role in connection.welcome().server.roles.list.as_slice() {
        let kind = match role.kind {
            RoleKind::Admin => " (d'office : les admins)",
            RoleKind::Visitor => " (d'office : sans autre rôle)",
            RoleKind::Everyone => " (d'office : tout le monde)",
            RoleKind::Custom => "",
        };
        println!("  #{} {}{kind}", role.id, role.name);
    }
}
