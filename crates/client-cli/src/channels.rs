//! `channels` subcommand: server display and management of categories and
//! channels (F10–F13, F26, F53, F73; admins for edits).

use std::path::Path;

use anyhow::Context;
use clap::{Subcommand, ValueEnum};
use disvoice_client_core::admin_tools::status_text;
use disvoice_client_core::{Connection, Role, ServerState};
use disvoice_protocol::{
    Bitrate, CategoryName, ChannelAudience, ChannelKind, ChannelName, ChannelType, HistoryMode,
    Position, SharePolicy,
};

use crate::ServerArgs;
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
        /// Tous, ou admins seulement.
        audience: AudienceArg,
    },
    /// Règle qui peut partager son écran dans un canal vocal (F119).
    SetShare {
        /// Identifiant du canal vocal.
        channel: u64,
        /// Tout le monde, admins seulement, ou personne.
        share: ShareArg,
    },
}

/// Share permission of a voice channel, as an argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ShareArg {
    /// Tout le monde.
    Everyone,
    /// Les admins seulement.
    Admins,
    /// Personne.
    Nobody,
}

impl From<ShareArg> for SharePolicy {
    fn from(share: ShareArg) -> Self {
        match share {
            ShareArg::Everyone => SharePolicy::Everyone,
            ShareArg::Admins => SharePolicy::Admins,
            ShareArg::Nobody => SharePolicy::Nobody,
        }
    }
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

/// Access to a channel, as an argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum AudienceArg {
    /// Tous les utilisateurs.
    Everyone,
    /// Les admins seulement.
    Admins,
}

impl From<AudienceArg> for ChannelAudience {
    fn from(audience: AudienceArg) -> Self {
        match audience {
            AudienceArg::Everyone => ChannelAudience::Everyone,
            AudienceArg::Admins => ChannelAudience::Admins,
        }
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
        CategoryEdit::Delete { category } => Ok(connection.delete_category(id(category)?).await?),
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
        } => Ok(connection
            .move_channel(id(channel)?, optional(category)?, Position(position))
            .await?),
        ChannelEdit::DeleteChannel { channel } => {
            Ok(connection.delete_channel(id(channel)?).await?)
        }
        ChannelEdit::SetBitrate { channel, kbps } => {
            let bitrate = Bitrate::from_kbps(kbps).context("invalid bitrate")?;
            Ok(connection
                .set_channel_bitrate(id(channel)?, bitrate)
                .await?)
        }
        ChannelEdit::SetHistory { channel, history } => Ok(connection
            .set_channel_history(id(channel)?, history.into())
            .await?),
        ChannelEdit::SetAudience { channel, audience } => Ok(connection
            .set_channel_audience(id(channel)?, audience.into())
            .await?),
        ChannelEdit::SetShare { channel, share } => Ok(connection
            .set_channel_share(id(channel)?, share.into())
            .await?),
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
            ChannelKind::Voice {
                bitrate,
                share,
                webcam,
                playback: _,
            } => {
                let kbps = bitrate.kbps();
                format!("vocal {kbps} kbit/s, partage : {share:?}, webcam : {webcam:?}")
            }
            ChannelKind::Text => "texte".to_owned(),
        };
        let history = match channel.history {
            HistoryMode::Full => "historique complet",
            HistoryMode::SinceJoin => "depuis l'arrivée",
        };
        let audience = match channel.audience {
            ChannelAudience::Everyone => "",
            ChannelAudience::Admins => ", réservé aux admins",
        };
        println!(
            "  [{category}] #{} {} ({kind}, {history}{audience}) — {} non-lu(s)",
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
