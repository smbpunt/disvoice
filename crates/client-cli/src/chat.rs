//! Sous-commande `chat` : envoyer, modifier, supprimer, lire l'historique,
//! marquer comme lu et écouter les messages en temps réel (F30–F35).

use std::path::Path;

use anyhow::{Context, bail};
use clap::Subcommand;
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelId, ChatMessage, MessageBody, ServerMessage, Timestamp};

use crate::ServerArgs;
use crate::online::{id, with_connection};

#[derive(Debug, Subcommand)]
pub(crate) enum ChatCommand {
    /// Envoie un message (texte brut, 2000 caractères au plus).
    Send {
        /// Identifiant du canal.
        channel: u64,
        /// Texte du message.
        text: String,
    },
    /// Modifie un de ses messages.
    Edit {
        /// Identifiant du message.
        message: u64,
        /// Nouveau texte.
        text: String,
    },
    /// Supprime un message (le sien, ou n'importe lequel pour un admin).
    Delete {
        /// Identifiant du message.
        message: u64,
    },
    /// Affiche une page de 50 messages, en remontant depuis `--before`.
    History {
        /// Identifiant du canal.
        channel: u64,
        /// Ne montrer que les messages plus anciens que celui-ci.
        #[arg(long)]
        before: Option<u64>,
    },
    /// Marque un canal comme lu jusqu'à ce message.
    Read {
        /// Identifiant du canal.
        channel: u64,
        /// Dernier message lu.
        message: u64,
    },
    /// Affiche les messages en temps réel jusqu'à Ctrl+C.
    Listen {
        /// Ne suivre que ce canal.
        #[arg(long)]
        channel: Option<u64>,
    },
}

/// Exécute la sous-commande sur le serveur.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: ChatCommand) -> anyhow::Result<()> {
    with_connection(dir, server, |mut connection| async move {
        execute(&mut connection, command).await?;
        Ok(connection)
    })
}

fn body(text: String) -> anyhow::Result<MessageBody> {
    MessageBody::new(text).context("message invalide (1 à 2000 caractères, texte brut)")
}

async fn execute(connection: &mut Connection, command: ChatCommand) -> anyhow::Result<()> {
    match command {
        ChatCommand::Send { channel, text } => {
            connection.send_message(id(channel)?, body(text)?).await?;
        }
        ChatCommand::Edit { message, text } => {
            connection.edit_message(id(message)?, body(text)?).await?;
        }
        ChatCommand::Delete { message } => connection.delete_message(id(message)?).await?,
        ChatCommand::History { channel, before } => {
            let before = before.map(id).transpose()?;
            let page = connection.fetch_history(id(channel)?, before).await?;
            for message in page.messages.iter().rev() {
                println!("{}", describe(message));
            }
            match page.next_before() {
                Some(next) => println!("… suite avec --before {next}"),
                None => println!("(début du canal)"),
            }
            return Ok(());
        }
        ChatCommand::Read { channel, message } => {
            connection.mark_read(id(channel)?, id(message)?).await?;
        }
        ChatCommand::Listen { channel } => {
            return listen(connection, channel.map(id).transpose()?).await;
        }
    }
    println!("Fait.");
    Ok(())
}

/// Affiche les événements du chat jusqu'à Ctrl+C ou la fermeture.
async fn listen(connection: &mut Connection, only: Option<ChannelId>) -> anyhow::Result<()> {
    let shown = |channel: ChannelId| only.is_none_or(|only| only == channel);
    loop {
        let message = tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            message = connection.next_message() => message.context("connexion interrompue")?,
        };
        if let ServerMessage::Disconnected { reason } = message {
            bail!("déconnecté par le serveur : {reason:?}");
        }
        if let Some((channel, line)) = chat_event(&message)
            && shown(channel)
        {
            println!("{line}");
        }
    }
}

/// Ligne à afficher pour un événement du chat ; `None` pour les autres
/// messages (présence, disposition, vocal).
fn chat_event(message: &ServerMessage) -> Option<(ChannelId, String)> {
    if let ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } =
        message
    {
        return Some((message.channel_id, describe(message)));
    }
    if let ServerMessage::MessageDeleted {
        channel_id,
        message_id,
    } = message
    {
        let line = format!("[canal {channel_id}] message {message_id} supprimé");
        return Some((*channel_id, line));
    }
    None
}

/// Une ligne par message : canal, numéro, date, auteur, texte (F31, F33).
fn describe(message: &ChatMessage) -> String {
    let edited = if message.edited_at.is_some() {
        " (modifié)"
    } else {
        ""
    };
    format!(
        "[canal {}] #{} {} {} : {}{edited}",
        message.channel_id,
        message.id,
        format_utc(message.created_at),
        message.author_nickname,
        message.body
    )
}

/// Date et heure UTC lisibles, `AAAA-MM-JJ hh:mm`.
fn format_utc(timestamp: Timestamp) -> String {
    let seconds = timestamp.0.div_euclid(1000);
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Conversion jours → date civile (algorithme de H. Hinnant).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        of_day / 3600,
        of_day % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_shown_in_utc() {
        assert_eq!(format_utc(Timestamp(0)), "1970-01-01 00:00");
        assert_eq!(format_utc(Timestamp(951_782_400_000)), "2000-02-29 00:00");
        assert_eq!(format_utc(Timestamp(1_795_804_200_000)), "2026-11-27 18:30");
    }
}
