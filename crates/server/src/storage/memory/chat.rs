//! Messages, mentions and mention spans in memory.

mod notes;
mod read_state;

use disvoice_protocol::{
    ChannelId, ChatMessage, MentionSet, MentionSpan, MentionSpans, MessageBody, MessageContent,
    MessageId, Nickname, PinState, PlaybackNote, QuotedContent, Reply, TextContent, Timestamp,
    UserId,
};
use disvoice_text::Query;

use super::MemoryStore;
use crate::chat::{
    ChannelLookup, ChatPlace, ConversationActivity, MentionDirectory, MentionProfile, MessageDraft,
    MessageReader, MessageWriter, Resolution, SearchReader, SpanPlace, searchable_text,
};
use crate::rights::direct::Seat;
use crate::rights::{ChannelPolicy, HistoryFloor, Searchable, Viewer};
use crate::roles::{RolesReader, powers_in};
use crate::storage::StoreError;

/// Message as stored: the nickname of the author and of each span is read
/// at display time.
#[derive(Debug, Clone)]
pub(super) struct StoredMessage {
    pub(super) id: MessageId,
    pub(super) channel_id: ChannelId,
    pub(super) author_id: UserId,
    pub(super) body: Option<MessageBody>,
    pub(super) created_at: Timestamp,
    edited_at: Option<Timestamp>,
    mentions: MentionSet,
    spans: Vec<SpanPlace>,
    reply_to: Option<MessageId>,
    /// Note of a playback: the message has neither text nor file (F539).
    pub(super) note: Option<PlaybackNote>,
}

impl MemoryStore {
    /// Identifier of the last existing message (0: none).
    pub(super) fn last_message_id(&self) -> u64 {
        self.messages
            .iter()
            .map(|message| message.id.get())
            .max()
            .unwrap_or(0)
    }

    pub(super) fn nickname_of(&self, user: UserId) -> Result<Nickname, StoreError> {
        self.users
            .iter()
            .find(|known| known.id == user)
            .map(|known| known.nickname.clone())
            .ok_or_else(|| StoreError::Corrupt("auteur inconnu".into()))
    }

    fn stored(&self, id: MessageId) -> Option<&StoredMessage> {
        self.messages.iter().find(|message| message.id == id)
    }

    /// Message quoted by `reply`: `unavailable` if it is deleted, or
    /// from another channel (inconsistent database), like in SQLite.
    fn quote(&self, reply: &StoredMessage, reply_to: MessageId) -> Result<Reply, StoreError> {
        let same_channel = |quoted: &&StoredMessage| quoted.channel_id == reply.channel_id;
        let Some(quoted) = self.stored(reply_to).filter(same_channel) else {
            return Ok(Reply::Unavailable);
        };
        Ok(Reply::Available {
            message_id: quoted.id,
            author_id: quoted.author_id,
            author_nickname: self.nickname_of(quoted.author_id)?,
            content: QuotedContent::of(&self.content_of(quoted)?),
        })
    }

    fn content_of(&self, stored: &StoredMessage) -> Result<MessageContent, StoreError> {
        if let Some(note) = &stored.note {
            return Ok(MessageContent::Playback(note.clone()));
        }
        let attachments = self.attachments_of(stored.id);
        let spans = stored
            .spans
            .iter()
            .map(|span| {
                Ok(MentionSpan {
                    start: span.start,
                    length: span.length,
                    user_id: span.user_id,
                    nickname: self.nickname_of(span.user_id)?,
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        TextContent::new(stored.body.clone(), attachments)
            .and_then(|content| content.with_mention_spans(MentionSpans::new(spans)?))
            .map(MessageContent::Text)
            .map_err(|error| StoreError::Corrupt(error.to_string()))
    }

    fn display(&self, stored: &StoredMessage) -> Result<ChatMessage, StoreError> {
        let mut message = ChatMessage {
            id: stored.id,
            channel_id: stored.channel_id,
            author_id: stored.author_id,
            author_role: self.roles_now()?.highest_of(stored.author_id).unwrap(),
            author_nickname: self.nickname_of(stored.author_id)?,
            author_avatar: self
                .avatars
                .get(&stored.author_id)
                .map(|avatar| avatar.id.clone()),
            content: self.content_of(stored)?,
            created_at: stored.created_at,
            edited_at: stored.edited_at,
            mentions: stored.mentions.clone(),
            reply: stored
                .reply_to
                .map(|id| self.quote(stored, id))
                .transpose()?,
            pin: if self.pins.contains(&stored.id) {
                PinState::Pinned
            } else {
                PinState::Unpinned
            },
            link_preview: None,
        };
        message.link_preview = self.shown_preview(&message);
        Ok(message)
    }
}

/// The memory storage knows only the channels of the layout: the
/// conversations are tested on SQLite.
impl ChannelLookup for MemoryStore {
    fn chat_place(&self, id: ChannelId) -> Result<Option<ChatPlace>, StoreError> {
        Ok(self
            .layout
            .channels
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| ChatPlace::Channel(ChannelPolicy::of(channel))))
    }

    fn seat(&self, _id: ChannelId, _user: UserId) -> Result<Option<Seat>, StoreError> {
        Ok(None)
    }

    fn seats(&self, _id: ChannelId) -> Result<Vec<Seat>, StoreError> {
        Ok(Vec::new())
    }

    fn standing(
        &self,
        _id: ChannelId,
        _user: UserId,
        _now: Timestamp,
    ) -> Result<Option<crate::rights::direct::Standing>, StoreError> {
        Ok(None)
    }
}

impl ConversationActivity for MemoryStore {
    fn record_message(
        &mut self,
        _id: ChannelId,
        _post: (Timestamp, UserId),
    ) -> Result<Vec<UserId>, StoreError> {
        Ok(Vec::new())
    }
}

impl MessageReader for MemoryStore {
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .find(|message| message.id == id)
            .map(|message| self.display(message))
            .transpose()
    }

    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .rev()
            .filter(|message| message.channel_id == channel)
            .filter(|message| before.is_none_or(|before| message.id < before))
            .filter(|message| floor.is_none_or(|floor| floor.admits(message.id)))
            .take(limit)
            .map(|message| self.display(message))
            .collect()
    }

    fn messages_after(
        &self,
        channel: ChannelId,
        after: MessageId,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .filter(|message| message.channel_id == channel && message.id > after)
            .filter(|message| floor.is_none_or(|floor| floor.admits(message.id)))
            .take(limit)
            .map(|message| self.display(message))
            .collect()
    }
}

impl MemoryStore {
    /// Stores a message, or the note of a playback.
    fn push_message(
        &mut self,
        draft: &MessageDraft,
        note: Option<PlaybackNote>,
    ) -> Result<MessageId, StoreError> {
        // Identifiers never reused, like AUTOINCREMENT.
        let last = self.messages.last().map_or(0, |message| message.id.get());
        let id = MessageId::new(last.max(self.highest_deleted_message_id) + 1)
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        self.messages.push(StoredMessage {
            id,
            channel_id: draft.channel_id,
            author_id: draft.author_id,
            body: draft.body.clone(),
            created_at: draft.created_at,
            edited_at: None,
            mentions: MentionSet::none(),
            spans: Vec::new(),
            reply_to: draft.reply_to,
            note,
        });
        Ok(id)
    }
}

impl MessageWriter for MemoryStore {
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError> {
        self.push_message(draft, None)
    }

    fn update_message(
        &mut self,
        id: MessageId,
        body: Option<&MessageBody>,
        edited_at: Timestamp,
    ) -> Result<(), StoreError> {
        if let Some(message) = self.messages.iter_mut().find(|message| message.id == id) {
            message.body = body.cloned();
            message.edited_at = Some(edited_at);
            message.spans.clear();
        }
        Ok(())
    }

    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError> {
        self.highest_deleted_message_id = self.highest_deleted_message_id.max(id.get());
        self.messages.retain(|message| message.id != id);
        self.forget_orphans();
        Ok(())
    }

    fn set_mentions(&mut self, id: MessageId, resolution: &Resolution) -> Result<(), StoreError> {
        if let Some(message) = self.messages.iter_mut().find(|message| message.id == id) {
            message.mentions = resolution.mentions.clone();
            message.spans = resolution.spans.clone();
        }
        Ok(())
    }
}

/// Without index: each message is compared by the pure rule (F221).
impl SearchReader for MemoryStore {
    fn search_messages(
        &self,
        query: &Query,
        within: &Searchable,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .rev()
            .filter(|message| before.is_none_or(|before| message.id < before))
            .filter(|message| within.admits(message.channel_id, message.id))
            .map(|message| self.display(message))
            .filter(|message| {
                message.as_ref().map_or(true, |message| {
                    query.matches(&searchable_text(&message.content))
                })
            })
            .take(limit)
            .collect()
    }
}

impl MentionDirectory for MemoryStore {
    fn mention_profiles(&self) -> Result<Vec<MentionProfile>, StoreError> {
        Ok(self
            .users
            .iter()
            .map(|user| MentionProfile {
                user_id: user.id,
                nickname: user.nickname.clone(),
                viewer: Viewer::new(powers_in(self, user.id).unwrap(), user.history_floor),
            })
            .collect())
    }
}
