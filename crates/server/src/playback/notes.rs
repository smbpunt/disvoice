//! The note an entry leaves in the chat once it really plays, or once it is
//! refused (F539, F540): a message in the name of the person who asked for
//! it, without text, in the text channel they launched it from. It holds
//! data only: each client writes the sentence in its own language, and the
//! voice channel is never named.
//!
//! The rights are read in the database when the note is written, not when the
//! entry is launched: the person may have disconnected, lost their role, been
//! banned, and the channel may be reserved or gone since.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId, PlaybackNote, Timestamp, UserId};

use crate::auth::login::{BanLookup, RoleLookup};
use crate::chat::{ChannelLookup, ChatPlace, MessageDraft, MessageReader, broadcast_chat};
use crate::hub::ChatEvent;
use crate::moderation::UserDirectory;
use crate::net::Context;
use crate::provisioning::Atomic;
use crate::rights::{self, Action};
use crate::storage::StoreError;

/// Where the note of an entry goes: kept with the entry from its launch,
/// apart from what the voice channel is told of it (F543). Neither `Clone`
/// nor `Copy`: [`leave`] takes it, so that an entry leaves one note at most
/// (F539).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NoteOrigin {
    requester: UserId,
    text_channel: ChannelId,
}

impl NoteOrigin {
    /// The entry asked for by `requester` from `text_channel`.
    pub(crate) fn new(requester: UserId, text_channel: ChannelId) -> Self {
        Self {
            requester,
            text_channel,
        }
    }
}

/// Note to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteDraft {
    /// Text channel.
    pub(crate) channel_id: ChannelId,
    /// Person who asked for the entry, author of the message.
    pub(crate) author_id: UserId,
    /// What was launched, and what became of it.
    pub(crate) note: PlaybackNote,
    /// Date of the message.
    pub(crate) created_at: Timestamp,
}

impl NoteDraft {
    /// The message that carries the note: no text, no target.
    pub(crate) fn message(&self) -> MessageDraft {
        MessageDraft {
            channel_id: self.channel_id,
            author_id: self.author_id,
            body: None,
            created_at: self.created_at,
            reply_to: None,
        }
    }
}

/// Writing of the notes.
pub(crate) trait NoteWriter {
    /// Stores a message with its note, found by its title (F540); its
    /// identifier grows with time.
    fn insert_note(&mut self, draft: &NoteDraft) -> Result<MessageId, StoreError>;
}

/// Leaves the note of an entry in the chat, then sends it to those who read
/// the channel. No note if the person can no longer write there (F539).
/// A failure is logged: it never stops what plays.
pub(crate) async fn leave(context: &Context, origin: NoteOrigin, note: PlaybackNote) {
    let draft = NoteDraft {
        channel_id: origin.text_channel,
        author_id: origin.requester,
        note,
        created_at: context.clock.now(),
    };
    let written = context.database.call(move |db| write(db, &draft)).await;
    let message = match written {
        Ok(Ok(Some(message))) => message,
        Ok(Ok(None)) => return,
        Ok(Err(error)) | Err(error) => {
            tracing::warn!("note of a playback not written: {error}");
            return;
        }
    };
    if let Err(error) = broadcast_chat(context, ChatEvent::Created, message).await {
        tracing::warn!("note of a playback not sent: {error:?}");
    }
}

/// Stores the note of `draft` and returns its message; `None` if its author
/// can no longer write in the channel.
fn write<S>(store: &mut S, draft: &NoteDraft) -> Result<Option<ChatMessage>, StoreError>
where
    S: UserDirectory + RoleLookup + BanLookup + ChannelLookup + MessageReader + NoteWriter + Atomic,
{
    store.atomically(|store| {
        if !may_write(store, (draft.author_id, draft.channel_id), draft.created_at)? {
            return Ok(None);
        }
        let id = store.insert_note(draft)?;
        let message = store.message(id)?;
        let message = message.ok_or_else(|| StoreError::Corrupt(format!("note {id} vanished")))?;
        Ok(Some(message))
    })
}

/// Can `user`, connected or not, write in this channel at `now`? Same right as
/// `send_message`; a banned member no longer writes anywhere. A conversation
/// never takes a note: nothing is launched from one (F516).
pub(super) fn may_write<S>(
    store: &S,
    (user, channel): (UserId, ChannelId),
    now: Timestamp,
) -> Result<bool, StoreError>
where
    S: UserDirectory + RoleLookup + BanLookup + ChannelLookup,
{
    let Some(author) = store.user_by_id(user)? else {
        return Ok(false);
    };
    let ban = store.ban_of(&author.public_key)?;
    if ban.is_some_and(|expiry| expiry.is_active_at(now)) {
        return Ok(false);
    }
    Ok(match store.chat_place(channel)? {
        Some(ChatPlace::Channel(policy)) => {
            let role = store.role_of_key(&author.public_key)?;
            rights::is_allowed(role, Action::Chat(policy))
        }
        Some(ChatPlace::Conversation(_)) | None => false,
    })
}

#[cfg(test)]
mod tests;
