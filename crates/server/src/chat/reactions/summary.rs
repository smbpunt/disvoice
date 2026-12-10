//! Reactions of a message in pure logic: emojis present and their order,
//! limit of 5 different emojis (F209), number of people under an emoji
//! and badges as seen by a reader (F206).

use disvoice_protocol::{
    Emoji, MAX_REACTION_EMOJIS, MessageId, MessageReaction, OwnReaction, ReactionCount, UserId,
};

/// A stored reaction: an emoji put by a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reaction {
    /// Emoji.
    pub(crate) emoji: Emoji,
    /// Who added it.
    pub(crate) user_id: UserId,
}

/// Different emojis of `reactions` (rows ordered from oldest to
/// newest), in the order of their oldest reaction still present.
pub(crate) fn emojis(reactions: &[Reaction]) -> Vec<Emoji> {
    let mut found: Vec<Emoji> = Vec::new();
    for reaction in reactions {
        if !found.contains(&reaction.emoji) {
            found.push(reaction.emoji);
        }
    }
    found
}

/// Can `emoji` be added to a message carrying `reactions` (F209)? An
/// emoji already carried, always; a new one, as long as the message carries
/// fewer than 5. An emoji that nobody has anymore is no longer in `reactions`
/// and therefore no longer counts.
pub(crate) fn admits(reactions: &[Reaction], emoji: Emoji) -> bool {
    let present = emojis(reactions);
    present.contains(&emoji) || present.len() < MAX_REACTION_EMOJIS
}

/// Number of people under `emoji`.
pub(crate) fn count(reactions: &[Reaction], emoji: Emoji) -> ReactionCount {
    let people = reactions
        .iter()
        .filter(|reaction| reaction.emoji == emoji)
        .count();
    ReactionCount(u32::try_from(people).unwrap_or(u32::MAX))
}

/// Badges of message `message_id` seen by `reader`, in the order of
/// `emojis`: number of people, and whether `reader` is one of them.
pub(crate) fn summary(
    message_id: MessageId,
    reactions: &[Reaction],
    reader: UserId,
) -> Vec<MessageReaction> {
    emojis(reactions)
        .into_iter()
        .map(|emoji| {
            let mine = Reaction {
                emoji,
                user_id: reader,
            };
            MessageReaction {
                message_id,
                emoji,
                count: count(reactions, emoji),
                own: if reactions.contains(&mine) {
                    OwnReaction::Reacted
                } else {
                    OwnReaction::None
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn emoji(text: &str) -> Emoji {
        Emoji::new(text).unwrap()
    }

    fn by(text: &str, id: u64) -> Reaction {
        Reaction {
            emoji: emoji(text),
            user_id: user(id),
        }
    }

    const FIVE: [&str; 5] = ["👍", "🎉", "😀", "🔥", "👀"];

    /// F209: at 5 emojis, a new one is refused, a carried emoji accepted;
    /// at 4, a new one passes. Two skin tones are two emojis.
    #[test]
    fn five_different_emojis_at_most() {
        let four: Vec<Reaction> = FIVE[..4].iter().map(|text| by(text, 1)).collect();
        assert!(admits(&four, emoji("👀")));
        let five: Vec<Reaction> = FIVE.iter().map(|text| by(text, 1)).collect();
        assert!(!admits(&five, emoji("🚀")));
        assert!(admits(&five, emoji("🎉")));
        assert!(!admits(&five, emoji("👍🏽")));
        // Several people under the same emoji take only one place.
        let crowded: Vec<Reaction> = (1..=9).map(|id| by("👍", id)).collect();
        assert_eq!(emojis(&crowded), [emoji("👍")]);
        assert!(admits(&crowded, emoji("🚀")));
    }

    /// F206: badges ordered by the oldest reaction still
    /// present, with the number and the reader's own "I reacted".
    #[test]
    fn summary_is_ordered_and_depends_on_the_reader() {
        let id = MessageId::new(7).unwrap();
        let reactions = [by("🎉", 2), by("👍", 1), by("🎉", 1), by("👍🏽", 3)];
        let seen = summary(id, &reactions, user(1));
        let shown: Vec<(&str, u32, OwnReaction)> = seen
            .iter()
            .map(|badge| (badge.emoji.as_str(), badge.count.0, badge.own))
            .collect();
        assert_eq!(
            shown,
            [
                ("🎉", 2, OwnReaction::Reacted),
                ("👍", 1, OwnReaction::Reacted),
                ("👍🏽", 1, OwnReaction::None),
            ]
        );
        assert!(seen.iter().all(|badge| badge.message_id == id));
        let other = summary(id, &reactions, user(2));
        assert_eq!(other[1].own, OwnReaction::None);
        assert!(summary(id, &[], user(1)).is_empty());
        assert_eq!(count(&reactions, emoji("🚀")), ReactionCount(0));
    }
}
