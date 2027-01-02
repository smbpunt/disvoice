//! `channels` subcommand: server display and management of categories and
//! channels (F10–F13, F26, F53, F73; admins for edits).

use std::path::Path;

use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use disvoice_client_core::admin_tools::status_text;
use disvoice_client_core::{Connection, Role, ServerState};
use disvoice_protocol::{
    Bitrate, CategoryName, ChannelAction, ChannelKind, ChannelName, ChannelType, ClientMessage,
    HistoryMode, Position, RoleIds, RoleKind, SettingValue, SettingsRequest, SettingsScope,
};

use crate::ServerArgs;
use crate::agreement::{Agreement, ask_agreeing};
use crate::online::{id, with_connection};

#[derive(Debug, Subcommand)]
pub(crate) enum ChannelCommand {
    /// Affiche catégories, canaux (avec non-lus) et utilisateurs en ligne.
    List,
    /// Modifications des catégories, réservées aux admins.
    #[command(flatten)]
    Category(CategoryEdit),
    /// Modifications des canaux, réservées aux admins.
    #[command(flatten)]
    Channel(ChannelEdit),
}

#[derive(Debug, Subcommand)]
pub(crate) enum CategoryEdit {
    /// Crée une catégorie en dernière position.
    #[command(name = "create-category")]
    Create {
        /// Nom de la catégorie.
        name: String,
    },
    /// Renomme une catégorie.
    #[command(name = "rename-category")]
    Rename {
        /// Identifiant de la catégorie.
        category: u64,
        /// Nouveau nom.
        name: String,
    },
    /// Déplace une catégorie.
    #[command(name = "move-category")]
    Move {
        /// Identifiant de la catégorie.
        category: u64,
        /// Nouvelle position (0 = première).
        position: u32,
    },
    /// Supprime une catégorie ; ses canaux passent hors catégorie.
    #[command(name = "delete-category")]
    Delete {
        /// Identifiant de la catégorie.
        category: u64,
        #[command(flatten)]
        agreement: Agreement,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum ChannelEdit {
    /// Crée un canal texte, ou vocal avec `--voice`.
    CreateChannel {
        /// Nom du canal.
        name: String,
        /// Canal vocal (avec son propre chat) plutôt que texte seul.
        #[arg(long)]
        voice: bool,
        /// Catégorie parente ; hors catégorie si absent.
        #[arg(long)]
        category: Option<u64>,
    },
    /// Renomme un canal.
    RenameChannel {
        /// Identifiant du canal.
        channel: u64,
        /// Nouveau nom.
        name: String,
    },
    /// Déplace un canal, éventuellement dans une autre catégorie.
    MoveChannel {
        /// Identifiant du canal.
        channel: u64,
        /// Nouvelle position dans la catégorie (0 = premier).
        position: u32,
        /// Catégorie de destination ; hors catégorie si absent.
        #[arg(long)]
        category: Option<u64>,
        #[command(flatten)]
        agreement: Agreement,
    },
    /// Supprime un canal et son historique.
    DeleteChannel {
        /// Identifiant du canal.
        channel: u64,
    },
    /// Règle le débit d'un canal vocal, de 32 à 128 kbit/s (F26).
    SetBitrate {
        /// Identifiant du canal.
        channel: u64,
        /// Débit en kbit/s.
        kbps: u32,
    },
    /// Règle l'historique d'un canal (F53).
    SetHistory {
        /// Identifiant du canal.
        channel: u64,
        /// Complet, ou depuis l'arrivée de chacun.
        history: HistoryArg,
    },
    /// Réserve un canal aux admins ou le rend à tous (F73).
    SetAudience {
        /// Identifiant du canal.
        channel: u64,
        /// Tout le monde, ou admins seulement.
        audience: AllowedArg,
        #[command(flatten)]
        agreement: Agreement,
    },
    /// Règle qui peut partager son écran dans un canal vocal (F119).
    SetShare {
        /// Identifiant du canal vocal.
        channel: u64,
        /// Tout le monde, ou admins seulement.
        share: AllowedArg,
    },
}

/// History of a channel, as an argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum HistoryArg {
    /// Tout l'historique.
    Full,
    /// Les messages postés après l'arrivée de chacun.
    SinceJoin,
}

impl From<HistoryArg> for HistoryMode {
    fn from(history: HistoryArg) -> Self {
        match history {
            HistoryArg::Full => HistoryMode::Full,
            HistoryArg::SinceJoin => HistoryMode::SinceJoin,
        }
    }
}

/// Who may do something in a channel, as an argument: the roles of the server
/// are in the configuration file.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum AllowedArg {
    /// Tout le monde.
    Everyone,
    /// Les admins seulement.
    Admins,
}

impl AllowedArg {
    /// The list of roles to set for `action`.
    fn value(self, connection: &Connection, action: ChannelAction) -> anyhow::Result<SettingValue> {
        let known = connection.welcome().server.roles.list.as_slice();
        let listed = known.iter().filter(|role| match self {
            Self::Everyone => role.kind == RoleKind::Everyone,
            Self::Admins => false,
        });
        let roles = RoleIds::new(listed.map(|role| role.id).collect())?;
        Ok(SettingValue::Allowed { action, roles })
    }
}

/// Exécute la sous-commande sur le serveur.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: ChannelCommand) -> anyhow::Result<()> {
    with_connection(dir, server, |mut connection| async move {
        match command {
            ChannelCommand::List => print_server(&ServerState::from_welcome(connection.welcome())),
            ChannelCommand::Category(edit) => {
                edit_category(&mut connection, edit).await?;
                println!("Fait.");
            }
            ChannelCommand::Channel(edit) => {
                edit_channel(&mut connection, edit).await?;
                println!("Fait.");
            }
        }
        Ok(connection)
    })
}

async fn edit_category(connection: &mut Connection, command: CategoryEdit) -> anyhow::Result<()> {
    let category_name = |name: String| CategoryName::new(name).context("invalid category name");
    match command {
        CategoryEdit::Create { name } => {
            Ok(connection.create_category(category_name(name)?).await?)
        }
        CategoryEdit::Rename { category, name } => Ok(connection
            .rename_category(id(category)?, category_name(name)?)
            .await?),
        CategoryEdit::Move { category, position } => Ok(connection
            .move_category(id(category)?, Position(position))
            .await?),
        CategoryEdit::Delete {
            category,
            agreement,
        } => {
            let category_id = id(category)?;
            let request = |confirmed| ClientMessage::DeleteCategory {
                category_id,
                confirmed,
            };
            ask_agreeing(connection, request, &agreement).await
        }
    }
}

async fn edit_channel(connection: &mut Connection, command: ChannelEdit) -> anyhow::Result<()> {
    let channel_name = |name: String| ChannelName::new(name).context("invalid channel name");
    let optional = |category: Option<u64>| category.map(id).transpose();
    match command {
        ChannelEdit::CreateChannel {
            name,
            voice,
            category,
        } => {
            let kind = if voice {
                ChannelType::Voice
            } else {
                ChannelType::Text
            };
            Ok(connection
                .create_channel(optional(category)?, channel_name(name)?, kind)
                .await?)
        }
        ChannelEdit::RenameChannel { channel, name } => Ok(connection
            .rename_channel(id(channel)?, channel_name(name)?)
            .await?),
        ChannelEdit::MoveChannel {
            channel,
            position,
            category,
            agreement,
        } => {
            let (channel_id, category_id) = (id(channel)?, optional(category)?);
            let request = |confirmed| ClientMessage::MoveChannel {
                channel_id,
                category_id,
                position: Position(position),
                confirmed,
            };
            ask_agreeing(connection, request, &agreement).await
        }
        ChannelEdit::DeleteChannel { channel } => {
            Ok(connection.delete_channel(id(channel)?).await?)
        }
        ChannelEdit::SetBitrate { channel, kbps } => {
            let bitrate = Bitrate::from_kbps(kbps).context("invalid bitrate")?;
            Ok(connection
                .set_channel_setting(id(channel)?, SettingValue::Bitrate { bitrate })
                .await?)
        }
        ChannelEdit::SetHistory { channel, history } => {
            let history = history.into();
            let value = SettingValue::History { history };
            Ok(connection.set_channel_setting(id(channel)?, value).await?)
        }
        ChannelEdit::SetAudience {
            channel,
            audience,
            agreement,
        } => {
            let channel_id = id(channel)?;
            let value = audience.value(connection, ChannelAction::View)?;
            let request = |confirmed| {
                ClientMessage::Settings(SettingsRequest::SetSetting {
                    scope: SettingsScope::Channel { channel_id },
                    value: value.clone(),
                    confirmed,
                })
            };
            ask_agreeing(connection, request, &agreement).await
        }
        ChannelEdit::SetShare { channel, share } => {
            let value = share.value(connection, ChannelAction::Share)?;
            Ok(connection.set_channel_setting(id(channel)?, value).await?)
        }
    }
}

fn print_server(state: &ServerState) {
    // The channels only: a conversation is never counted (F371).
    let unread: u64 = state
        .channels()
        .iter()
        .map(|channel| state.unread(channel.id))
        .sum();
    println!(
        "Serveur « {} » — {unread} non-lu(s) — vous êtes {:?}",
        state.name(),
        state.role()
    );
    for channel in state.channels() {
        let category = channel
            .category_id
            .and_then(|id| state.categories().iter().find(|c| c.id == id))
            .map_or_else(|| "—".to_owned(), |c| format!("{} #{}", c.name, c.id));
        let kind = match channel.kind {
            ChannelKind::Voice { bitrate } => format!("vocal {} kbit/s", bitrate.kbps()),
            ChannelKind::Text => "texte".to_owned(),
        };
        let history = match channel.history {
            HistoryMode::Full => "historique complet",
            HistoryMode::SinceJoin => "depuis l'arrivée",
            HistoryMode::Unknown => "historique inconnu",
        };
        println!(
            "  [{category}] #{} {} ({kind}, {history}) — {} non-lu(s)",
            channel.id,
            channel.name,
            state.unread(channel.id)
        );
    }
    println!("En ligne :");
    for user in state.users() {
        println!(
            "  #{} {} ({:?}, {})",
            user.user_id,
            user.nickname,
            Role::of(&user.standing),
            status_text(user.status)
        );
    }
}
