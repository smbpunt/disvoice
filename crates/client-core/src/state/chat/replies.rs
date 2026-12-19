//! Replies to my messages among a channel's unread messages (F215), counted
//! apart from the mentions as the server does (`UnreadCount.replies`): a
//! message that mentions me, by `@nickname` or `@all`, is a mention and
//! never also a reply. Whether these replies notify me or not (F216)
//! is decided by the model, which reads these counters.
//!
//! Line of the quoted message (F212, F213): it follows an edit of that
//! message, and says "Message deleted" once it is deleted.

use std::collections::BTreeMap;

use disvoice_protocol::{ChatMessage, MessageId, QuotedContent, Reply, UserId};

/// Quoted message, if it is mine, by this message from someone else that I can
/// read in full; `None` otherwise. A reply to oneself does not notify me
/// (F215), nor does an unreadable or deleted quoted message.
pub(crate) fn cited_mine(message: &ChatMessage, me: UserId) -> Option<MessageId> {
    match &message.reply {
        Some(Reply::Available {
            message_id,
            author_id,
            ..
        }) if *author_id == me && message.author_id != me => Some(*message_id),
        Some(Reply::Available { .. } | Reply::Unavailable) | None => None,
    }
}

/// The message `cited` was edited: the line of `message`, if it quotes it,
/// follows its new text and the current nickname of its author (F212).
pub(crate) fn quote_edited(message: &mut ChatMessage, cited: &ChatMessage) {
    if let Some(Reply::Available {
        message_id,
        author_nickname,
        content,
        ..
    }) = &mut message.reply
        && *message_id == cited.id
    {
        *content = QuotedContent::of(&cited.content);
        author_nickname.clone_from(&cited.author_nickname);
    }
}

/// The message `cited` was deleted: the line of `message`, if it quotes it,
/// says "Message deleted" (F213), like the server on reload.
pub(crate) fn quote_deleted(message: &mut ChatMessage, cited: MessageId) {
    if matches!(
        &message.reply,
        Some(Reply::Available { message_id, .. }) if *message_id == cited
    ) {
        message.reply = Some(Reply::Unavailable);
    }
}

/// Unread messages that reply to one of my messages without mentioning me.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UnreadReplies {
    /// Announced by `welcome`, predating the session.
    before_session: u64,
    /// Received during the session, with the message they quote: a
    /// reply to a deleted message no longer notifies (F215).
    ids: BTreeMap<MessageId, MessageId>,
    /// The most recent of them, kept whole: received while the window is
    /// detached, it is not in the window (F170).
    last: Option<ChatMessage>,
}

impl UnreadReplies {
    /// Unread replies announced by `welcome`.
    pub(crate) fn before_session(count: u64) -> Self {
        Self {
            before_session: count,
            ..Self::default()
        }
    }

    /// Unread replies announced by the server for a conversation, counted
    /// through `through`: they replace those received up to it.
    pub(crate) fn announced(&mut self, count: u64, through: Option<MessageId>) {
        self.before_session = count;
        self.ids
            .retain(|id, _| through.is_none_or(|through| *id > through));
        let ids = &self.ids;
        if self
            .last
            .as_ref()
            .is_some_and(|last| !ids.contains_key(&last.id))
        {
            self.last = None;
        }
    }

    /// The reply `id`, announced in the server's count, is now counted
    /// by its identifier: it leaves the count.
    pub(crate) fn counted_apart(&mut self, id: MessageId) {
        if self.ids.contains_key(&id) {
            self.before_session = self.before_session.saturating_sub(1);
        }
    }

    /// Everything read, the whole place loaded and empty.
    pub(crate) fn mark_all_read(&mut self) {
        self.before_session = 0;
        self.ids.clear();
        self.last = None;
    }

    /// Number of unread replies.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn count(&self) -> u64 {
        self.before_session + self.ids.len() as u64
    }

    /// Most recent unread reply received during the session, and the
    /// whole message if it is kept.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn last(&self) -> Option<(MessageId, Option<&ChatMessage>)> {
        let last = *self.ids.keys().next_back()?;
        let kept = self.last.as_ref().filter(|message| message.id == last);
        Some((last, kept))
    }

    /// Most recent unread reply kept whole, to change (F280).
    pub(crate) fn last_mut(&mut self) -> Option<&mut ChatMessage> {
        self.last.as_mut()
    }

    /// Files an unread message from someone else (new or edited): reply to one of
    /// my messages if it does not already mention me (`mentioned`), nothing
    /// otherwise.
    pub(crate) fn arrived(&mut self, message: &ChatMessage, me: UserId, mentioned: bool) {
        self.ids.remove(&message.id);
        let Some(cited) = cited_mine(message, me).filter(|_| !mentioned) else {
            return;
        };
        self.ids.insert(message.id, cited);
        if self.last.as_ref().is_none_or(|last| last.id <= message.id) {
            self.last = Some(message.clone());
        }
    }

    /// Deleted message: removed if it was a reply, and the replies
    /// that quoted it no longer count.
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.ids.retain(|reply, cited| *reply != id && *cited != id);
        let ids = &self.ids;
        if self
            .last
            .as_ref()
            .is_some_and(|last| !ids.contains_key(&last.id))
        {
            self.last = None;
        }
    }

    /// Read up to `up_to`, replies from before the session included.
    pub(crate) fn mark_read(&mut self, up_to: MessageId) {
        self.before_session = 0;
        self.ids.retain(|id, _| *id > up_to);
        if self.last.as_ref().is_some_and(|last| last.id <= up_to) {
            self.last = None;
        }
    }
}

#[cfg(test)]
mod tests;
