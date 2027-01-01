//! The notes that the music and the videos leave in the chat: that of an entry,
//! as soon as its turn comes for a video, once it really plays for a piece of
//! music, or when it is refused (F539, F540); or the only one of a playlist, as
//! soon as it is added (F563). A message in the name of the person who asked
//! for it, without text, in the text channel they launched it from. It holds
//! data only: each client writes the sentence in its own language, and the
//! voice channel is never named.
//!
//! The rights are read in the database when the note is written, not when the
//! entry is launched: the person may have disconnected, lost their role, been
//! banned, and the channel may be reserved or gone since.

pub(super) mod writing;

use disvoice_protocol::{
    ChannelAction, ChannelId, ChatMessage, MessageId, PlaybackEntryId, PlaybackNote,
    PlaybackOutcome, Timestamp, UserId,
};

use crate::auth::login::BanLookup;
use crate::chat::{ChannelLookup, ChatPlace, MessageDraft, MessageReader};
use crate::moderation::UserDirectory;
use crate::provisioning::Atomic;
use crate::rights::{self, Viewer};
use crate::roles::{RolesReader, powers_in};
use crate::storage::StoreError;

/// Where a note goes: kept with the entry from its launch, apart from what the
/// voice channel is told of it (F543). Neither `Clone` nor `Copy`:
/// [`NoteOrder::Leave`] takes it, so that an entry leaves one note at most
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

    /// Changes what the note of an entry says became of it; a message that is
    /// gone, or is no such note, is left as it is.
    fn correct_note(&mut self, id: MessageId, outcome: PlaybackOutcome) -> Result<(), StoreError>;
}

/// Something to write in the chat: the queues order it, [`writing`] does it, one
/// after the other.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NoteOrder {
    /// Leaves this note, that of everything launched with the entry `launch`:
    /// itself, or its playlist (F563).
    Leave {
        launch: PlaybackEntryId,
        origin: NoteOrigin,
        note: PlaybackNote,
    },
    /// The last entry of its queue to have left a note is refused after all:
    /// the note says so (F539).
    Correct {
        entry_id: PlaybackEntryId,
        outcome: PlaybackOutcome,
    },
}

/// Corrects the note `id` and returns its message, `None` if it is gone. It is
/// no edit: the message does not say that it was edited.
fn corrected<S>(
    store: &mut S,
    id: MessageId,
    outcome: PlaybackOutcome,
) -> Result<Option<ChatMessage>, StoreError>
where
    S: MessageReader + NoteWriter + Atomic,
{
    store.atomically(|store| {
        store.correct_note(id, outcome)?;
        store.message(id)
    })
}

/// Stores the note of `draft` and returns its message; `None` if its author
/// can no longer write in the channel.
fn write<S>(store: &mut S, draft: &NoteDraft) -> Result<Option<ChatMessage>, StoreError>
where
    S: UserDirectory
        + RolesReader
        + BanLookup
        + ChannelLookup
        + MessageReader
        + NoteWriter
        + Atomic,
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
    S: UserDirectory + RolesReader + BanLookup + ChannelLookup,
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
            let viewer = Viewer::new(powers_in(store, user)?);
            rights::authorize_there(viewer, channel, policy, ChannelAction::Write).is_ok()
        }
        Some(ChatPlace::Conversation(_)) | None => false,
    })
}

#[cfg(test)]
mod tests;
