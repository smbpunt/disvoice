//! `chat` subcommand: send, edit, delete, read history, mark as read and
//! listen to messages in real time (F30–F35). Sending, reading and
//! listening name a channel of the layout, never a conversation (F371).
//! Editing and deleting take a message identifier alone, as the protocol
//! does: one of a conversation is not refused, but nothing of it is read
//! or printed.

use std::path::Path;

use anyhow::{Context, bail};
use clap::Subcommand;
use disvoice_client_core::{Connection, ServerState, UtcDateTime};
use disvoice_protocol::{
    ChannelId, ChatMessage, MessageBody, MessageContent, PlaybackNote, ServerMessage, Timestamp,
};

use crate::ServerArgs;
use crate::conversations::in_layout;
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
    /// Affiche une page de 50 messages, en remontant depuis `--before`,
    /// avec les pseudos actuels joints par le serveur à la lecture.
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
    MessageBody::new(text).context("invalid message (1 to 2000 characters, plain text)")
}

/// A channel of the layout given on the command line; a conversation is
/// refused like an unknown channel.
fn layout_channel(connection: &Connection, value: u64) -> anyhow::Result<ChannelId> {
    let channel = id(value)?;
    if !in_layout(&connection.welcome().server.channels, channel) {
        bail!("unknown channel: {value}");
    }
    Ok(channel)
}

async fn execute(connection: &mut Connection, command: ChatCommand) -> anyhow::Result<()> {
    match command {
        ChatCommand::Send { channel, text } => {
            let channel = layout_channel(connection, channel)?;
            connection.send_message(channel, body(text)?).await?;
        }
        ChatCommand::Edit { message, text } => {
            connection.edit_message(id(message)?, body(text)?).await?;
        }
        ChatCommand::Delete { message } => connection.delete_message(id(message)?).await?,
        ChatCommand::History { channel, before } => {
            let before = before.map(id).transpose()?;
            let channel = layout_channel(connection, channel)?;
            let page = connection.fetch_history(channel, before).await?;
            // No rename received yet: the nicknames are those the server
            // joins when it reads the page, the current ones.
            let state = ServerState::from_welcome(connection.welcome());
            for message in page.messages.iter().rev() {
                println!("{}", describe(message, &state));
            }
            match page.next_before() {
                Some(next) => println!("… suite avec --before {next}"),
                None => println!("(début du canal)"),
            }
            return Ok(());
        }
        ChatCommand::Read { channel, message } => {
            let channel = layout_channel(connection, channel)?;
            connection.mark_read(channel, id(message)?).await?;
        }
        ChatCommand::Listen { channel } => {
            let only = channel
                .map(|value| layout_channel(connection, value))
                .transpose()?;
            return listen(connection, only).await;
        }
    }
    println!("Fait.");
    Ok(())
}

/// Prints chat events of the layout until Ctrl+C or close.
async fn listen(connection: &mut Connection, only: Option<ChannelId>) -> anyhow::Result<()> {
    let shown = |state: &ServerState, channel: ChannelId| {
        in_layout(state.channels(), channel) && only.is_none_or(|only| only == channel)
    };
    // Follows the renames, for the authors and the mentions (F280, F281).
    let mut state = ServerState::from_welcome(connection.welcome());
    loop {
        let message = tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            message = connection.next_message() => message.context("connection interrupted")?,
        };
        if let ServerMessage::Disconnected { reason } = message {
            bail!("disconnected by the server: {reason:?}");
        }
        state.apply(&message);
        if let Some((channel, line)) = chat_event(&message, &state)
            && shown(&state, channel)
        {
            println!("{line}");
        }
    }
}

/// Line to print for a chat event; `None` for other messages (presence,
/// layout, voice).
fn chat_event(message: &ServerMessage, state: &ServerState) -> Option<(ChannelId, String)> {
    if let ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } =
        message
    {
        return Some((message.channel_id, describe(message, state)));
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

/// One line per message: channel, number, date, author, text (F31, F33),
/// with the current nicknames of the author and of the mentioned members
/// (F280, F281).
fn describe(message: &ChatMessage, state: &ServerState) -> String {
    let edited = if message.edited_at.is_some() {
        " (modifié)"
    } else {
        ""
    };
    let shown = match &message.content {
        MessageContent::Text(content) => {
            state.shown_text(content.body_text(), content.mention_spans())
        }
        MessageContent::Playback(note) => note_title(note).into(),
        MessageContent::Unknown => "(contenu inconnu de cette version)".into(),
    };
    format!(
        "[canal {}] #{} {} {} : {}{edited}",
        message.channel_id,
        message.id,
        format_utc(message.created_at),
        state.author_nickname(message),
        shown
    )
}

/// Title of what was launched; a playlist may have none.
fn note_title(note: &PlaybackNote) -> &str {
    match note {
        PlaybackNote::Entry(note) => note.title.as_str(),
        PlaybackNote::Playlist(note) => {
            let title = note.title.as_ref();
            title.map_or(note.playlist_id.as_str(), |title| title.as_str())
        }
    }
}

/// Readable UTC date and time, `YYYY-MM-DD hh:mm`.
fn format_utc(timestamp: Timestamp) -> String {
    let at = UtcDateTime::of(timestamp);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        at.year, at.month, at.day, at.hour, at.minute
    )
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
