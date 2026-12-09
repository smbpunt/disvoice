//! Réactions d'un message en logique pure : emojis présents et leur ordre,
//! limite de 5 emojis différents (F209), nombre de personnes sous un emoji
//! et pastilles vues par un lecteur (F206).

use disvoice_protocol::{
    Emoji, MAX_REACTION_EMOJIS, MessageId, MessageReaction, OwnReaction, ReactionCount, UserId,
};

/// Une réaction enregistrée : un emoji mis par une personne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reaction {
    /// Emoji.
    pub(crate) emoji: Emoji,
    /// Qui l'a mis.
    pub(crate) user_id: UserId,
}

/// Emojis différents de `reactions` (rangées de la plus ancienne à la plus
/// récente), dans l'ordre de leur plus ancienne réaction encore présente.
pub(crate) fn emojis(reactions: &[Reaction]) -> Vec<Emoji> {
    let mut found: Vec<Emoji> = Vec::new();
    for reaction in reactions {
        if !found.contains(&reaction.emoji) {
            found.push(reaction.emoji);
        }
    }
    found
}

/// Peut-on ajouter `emoji` à un message qui porte `reactions` (F209) ? Un
/// emoji déjà porté, toujours ; un nouveau, tant que le message en porte
/// moins de 5. Un emoji qui n'a plus personne n'est plus dans `reactions`
/// et ne compte donc plus.
pub(crate) fn admits(reactions: &[Reaction], emoji: Emoji) -> bool {
    let present = emojis(reactions);
    present.contains(&emoji) || present.len() < MAX_REACTION_EMOJIS
}

/// Nombre de personnes sous `emoji`.
pub(crate) fn count(reactions: &[Reaction], emoji: Emoji) -> ReactionCount {
    let people = reactions
        .iter()
        .filter(|reaction| reaction.emoji == emoji)
        .count();
    ReactionCount(u32::try_from(people).unwrap_or(u32::MAX))
}

/// Pastilles du message `message_id` vues par `reader`, dans l'ordre de
/// `emojis` : nombre de personnes, et si `reader` en fait partie.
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

    /// F209 : à 5 emojis, un nouveau est refusé, un emoji porté accepté ;
    /// à 4, un nouveau passe. Deux teintes sont deux emojis.
    #[test]
    fn five_different_emojis_at_most() {
        let four: Vec<Reaction> = FIVE[..4].iter().map(|text| by(text, 1)).collect();
        assert!(admits(&four, emoji("👀")));
        let five: Vec<Reaction> = FIVE.iter().map(|text| by(text, 1)).collect();
        assert!(!admits(&five, emoji("🚀")));
        assert!(admits(&five, emoji("🎉")));
        assert!(!admits(&five, emoji("👍🏽")));
        // Plusieurs personnes sous un même emoji ne prennent qu'une place.
        let crowded: Vec<Reaction> = (1..=9).map(|id| by("👍", id)).collect();
        assert_eq!(emojis(&crowded), [emoji("👍")]);
        assert!(admits(&crowded, emoji("🚀")));
    }

    /// F206 : pastilles rangées par la plus ancienne réaction encore
    /// présente, avec le nombre et « j'ai réagi » propre au lecteur.
    #[test]
    fn summary_is_ordered_and_depends_on_the_reader() {
        let id = MessageId::new(7).unwrap();
        let reactions = [by("🎉", 2), by("👍", 1), by("🎉", 1), by("👍🏽", 3)];
        let seen = summary(id, &reactions, user(1));
        let shown: Vec<(&str, u32, OwnReaction)> = seen
            .iter()
            .map(|pastille| (pastille.emoji.as_str(), pastille.count.0, pastille.own))
            .collect();
        assert_eq!(
            shown,
            [
                ("🎉", 2, OwnReaction::Reacted),
                ("👍", 1, OwnReaction::Reacted),
                ("👍🏽", 1, OwnReaction::None),
            ]
        );
        assert!(seen.iter().all(|pastille| pastille.message_id == id));
        let other = summary(id, &reactions, user(2));
        assert_eq!(other[1].own, OwnReaction::None);
        assert!(summary(id, &[], user(1)).is_empty());
        assert_eq!(count(&reactions, emoji("🚀")), ReactionCount(0));
    }
}
