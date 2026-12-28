//! Reactions of a channel's loaded messages (F206, F207, F209), as
//! pure logic: one badge per emoji, in the order of `history` then of
//! arrival, with the number of people and my reaction noted apart.
//!
//! `history` replaces the reactions of the messages of its page; live,
//! `reaction_changed` gives the new count and `reaction_cleared` removes
//! a badge. An event on a message that is not loaded (detached window,
//! unknown or already deleted message) is ignored: the page that
//! loads it will carry its reactions. Two `reaction_changed` arriving in
//! reverse order leave the second-to-last count until reload
//! (known protocol limit): nothing gets stuck.

use std::collections::{HashMap, HashSet};

#[cfg(any(feature = "share", test))]
use disvoice_protocol::ChannelId;
use disvoice_protocol::{
    Emoji, History, MessageId, MessageReaction, OwnReaction, ReactionChange, ReactionCount,
    ServerMessage, UserId,
};

/// Pastille : un emoji sous un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chip {
    pub(crate) emoji: Emoji,
    /// Number of people, at least 1.
    pub(crate) count: u32,
    /// I reacted with this emoji (F206).
    pub(crate) mine: bool,
}

/// `reaction_changed`: who, which direction, and the new count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Changed {
    pub(crate) emoji: Emoji,
    pub(crate) user: UserId,
    pub(crate) change: ReactionChange,
    pub(crate) count: ReactionCount,
}

/// Badges of a channel's loaded messages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reactions {
    by_message: HashMap<MessageId, Vec<Chip>>,
    /// Messages of the page the window has just taken, waiting for
    /// their reactions.
    taken: Option<HashSet<MessageId>>,
}

impl Reactions {
    /// Badges of a message, in their display order.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn of(&self, message: MessageId) -> &[Chip] {
        self.by_message.get(&message).map_or(&[], Vec::as_slice)
    }

    /// The window has taken a page: its messages await their reactions.
    pub(crate) fn taken(&mut self, messages: impl Iterator<Item = MessageId>) {
        self.taken = Some(messages.collect());
    }

    /// Reactions of the page taken: its messages now have exactly
    /// those it carries, filed as it files them. `false` if
    /// no page was taken (page ignored by the window).
    pub(crate) fn page(&mut self, reactions: &[MessageReaction]) -> bool {
        let Some(page) = self.taken.take() else {
            return false;
        };
        for id in &page {
            self.by_message.remove(id);
        }
        for reaction in reactions {
            if !page.contains(&reaction.message_id) || reaction.count.0 == 0 {
                continue;
            }
            let chip = Chip {
                emoji: reaction.emoji,
                count: reaction.count.0,
                mine: reaction.own == OwnReaction::Reacted,
            };
            let chips = self.by_message.entry(reaction.message_id).or_default();
            match chips.iter_mut().find(|known| known.emoji == chip.emoji) {
                Some(known) => *known = chip,
                None => chips.push(chip),
            }
        }
        true
    }

    /// `reaction_changed` of a loaded message: the count follows the server;
    /// a new emoji goes after the others, a badge at 0
    /// disappears, and nothing moves when someone withdraws (F206, F207).
    pub(crate) fn changed(&mut self, message: MessageId, event: Changed, me: UserId) {
        let chips = self.by_message.entry(message).or_default();
        let found = chips.iter().position(|chip| chip.emoji == event.emoji);
        match (found, event.count.0) {
            (Some(index), 0) => {
                chips.remove(index);
            }
            (Some(index), count) => {
                let chip = &mut chips[index];
                chip.count = count;
                if event.user == me {
                    chip.mine = event.change == ReactionChange::Added;
                }
            }
            (None, 0) => {}
            (None, count) => chips.push(Chip {
                emoji: event.emoji,
                count,
                mine: event.user == me && event.change == ReactionChange::Added,
            }),
        }
        if chips.is_empty() {
            self.by_message.remove(&message);
        }
    }

    /// `reaction_cleared`: the badge disappears for everyone (F210).
    pub(crate) fn cleared(&mut self, message: MessageId, emoji: Emoji) {
        if let Some(chips) = self.by_message.get_mut(&message) {
            chips.retain(|chip| chip.emoji != emoji);
            if chips.is_empty() {
                self.by_message.remove(&message);
            }
        }
    }

    /// Deleted message: its reactions with it (F207).
    pub(crate) fn forget(&mut self, message: MessageId) {
        self.by_message.remove(&message);
    }

    /// Keeps only the reactions of the messages still loaded.
    pub(crate) fn retain(&mut self, loaded: impl Fn(MessageId) -> bool) {
        self.by_message.retain(|id, _| loaded(*id));
    }
}

/// Reactions as seen by the model and kept up to date by the events.
impl super::ServerState {
    /// Badges of a loaded message of a channel (F206).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn reactions(&self, channel: ChannelId, message: MessageId) -> &[Chip] {
        self.chats
            .get(&channel)
            .map_or(&[], |chat| chat.reactions().of(message))
    }

    /// `reaction_changed`, for a loaded message only.
    pub(super) fn reaction_changed(&mut self, message: &ServerMessage) {
        let ServerMessage::ReactionChanged {
            channel_id,
            message_id,
            emoji,
            user_id,
            change,
            count,
        } = message
        else {
            return;
        };
        let me = self.me;
        let event = Changed {
            emoji: *emoji,
            user: *user_id,
            change: *change,
            count: *count,
        };
        if let Some(reactions) = self.chat_mut(*channel_id).loaded_reactions(*message_id) {
            reactions.changed(*message_id, event, me);
        }
    }

    /// `reaction_cleared`, for a loaded message only.
    pub(super) fn reaction_cleared(&mut self, message: &ServerMessage) {
        let ServerMessage::ReactionCleared {
            channel_id,
            message_id,
            emoji,
        } = message
        else {
            return;
        };
        if let Some(reactions) = self.chat_mut(*channel_id).loaded_reactions(*message_id) {
            reactions.cleared(*message_id, *emoji);
        }
    }

    /// After each message: `history` whose page has just been taken
    /// gives its reactions.
    pub(super) fn page_reactions(&mut self, message: &ServerMessage) {
        if let ServerMessage::History(History {
            channel_id,
            reactions,
            ..
        }) = message
            && let Some(chat) = self.chats.get_mut(channel_id)
        {
            chat.page_reactions(reactions);
        }
    }
}

#[cfg(test)]
mod tests;
