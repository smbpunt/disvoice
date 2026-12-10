//! Réactions des messages chargés d'un canal (F206, F207, F209), en
//! logique pure : une pastille par emoji, dans l'ordre de `history` puis
//! d'arrivée, avec le nombre de personnes et ma réaction notée à part.
//!
//! `history` remplace les réactions des messages de sa page ; en direct,
//! `reaction_changed` donne le nouveau nombre et `reaction_cleared` retire
//! une pastille. Un événement sur un message qui n'est pas chargé (fenêtre
//! détachée, message inconnu ou déjà supprimé) est ignoré : la page qui le
//! chargera portera ses réactions. Deux `reaction_changed` arrivés dans
//! l'ordre inverse laissent l'avant-dernier nombre jusqu'au rechargement
//! (limite connue du protocole) : rien ne se bloque.

use std::collections::{HashMap, HashSet};

#[cfg(any(feature = "share", test))]
use disvoice_protocol::ChannelId;
use disvoice_protocol::{
    Emoji, MessageId, MessageReaction, OwnReaction, ReactionChange, ReactionCount, ServerMessage,
    UserId,
};

/// Pastille : un emoji sous un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chip {
    pub(crate) emoji: Emoji,
    /// Nombre de personnes, au moins 1.
    pub(crate) count: u32,
    /// J'ai réagi avec cet emoji (F206).
    pub(crate) mine: bool,
}

/// `reaction_changed` : qui, quel sens, et le nouveau nombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Changed {
    pub(crate) emoji: Emoji,
    pub(crate) user: UserId,
    pub(crate) change: ReactionChange,
    pub(crate) count: ReactionCount,
}

/// Pastilles des messages chargés d'un canal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reactions {
    by_message: HashMap<MessageId, Vec<Chip>>,
    /// Messages de la page que la fenêtre vient de prendre, en attente de
    /// ses réactions.
    taken: Option<HashSet<MessageId>>,
}

impl Reactions {
    /// Pastilles d'un message, dans leur ordre d'affichage.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn of(&self, message: MessageId) -> &[Chip] {
        self.by_message.get(&message).map_or(&[], Vec::as_slice)
    }

    /// La fenêtre a pris une page : ses messages attendent ses réactions.
    pub(crate) fn taken(&mut self, messages: impl Iterator<Item = MessageId>) {
        self.taken = Some(messages.collect());
    }

    /// Réactions de la page prise : ses messages ont désormais exactement
    /// celles qu'elle porte, rangées comme elle les range. `false` si
    /// aucune page n'a été prise (page ignorée par la fenêtre).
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

    /// `reaction_changed` d'un message chargé : le nombre suit le serveur ;
    /// un emoji nouveau se place après les autres, une pastille à 0
    /// disparaît, et rien ne bouge quand quelqu'un se retire (F206, F207).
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

    /// `reaction_cleared` : la pastille disparaît pour tous (F210).
    pub(crate) fn cleared(&mut self, message: MessageId, emoji: Emoji) {
        if let Some(chips) = self.by_message.get_mut(&message) {
            chips.retain(|chip| chip.emoji != emoji);
            if chips.is_empty() {
                self.by_message.remove(&message);
            }
        }
    }

    /// Message supprimé : ses réactions avec lui (F207).
    pub(crate) fn forget(&mut self, message: MessageId) {
        self.by_message.remove(&message);
    }

    /// Ne garde que les réactions des messages encore chargés.
    pub(crate) fn retain(&mut self, loaded: impl Fn(MessageId) -> bool) {
        self.by_message.retain(|id, _| loaded(*id));
    }
}

/// Réactions vues du modèle et tenues à jour par les événements.
impl super::ServerState {
    /// Pastilles d'un message chargé d'un canal (F206).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn reactions(&self, channel: ChannelId, message: MessageId) -> &[Chip] {
        self.chats
            .get(&channel)
            .map_or(&[], |chat| chat.reactions().of(message))
    }

    /// `reaction_changed`, pour un message chargé seulement.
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

    /// `reaction_cleared`, pour un message chargé seulement.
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

    /// Après chaque message : `history` dont la page vient d'être prise
    /// donne ses réactions.
    pub(super) fn page_reactions(&mut self, message: &ServerMessage) {
        if let ServerMessage::History {
            channel_id,
            reactions,
            ..
        } = message
            && let Some(chat) = self.chats.get_mut(channel_id)
        {
            chat.page_reactions(reactions);
        }
    }
}

#[cfg(test)]
mod tests;
