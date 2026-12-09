//! Pages bornées en octets (F32 étendue), en logique pure : une page
//! s'arrête avant que sa trame, une fois en JSON, dépasse `MAX_PAGE_BYTES`,
//! réactions jointes comprises, et garde toujours au moins un message.

use std::ops::Range;

use disvoice_protocol::{ChannelId, ChatMessage, HistoryState, MessageReaction, ServerMessage};

/// Message à garder en priorité quand la page ne tient pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// Les derniers de la liste (les plus récents : ancres `latest`,
    /// `before`).
    Last,
    /// Les premiers de la liste (ceux qui suivent l'ancre : `after`).
    First,
    /// Le message à cet indice, puis ses plus proches voisins : les plus
    /// éloignés partent d'abord, un côté puis l'autre, le plus récent
    /// d'abord à distance égale (`around`).
    Around(usize),
}

/// Octets d'un élément de liste en JSON, virgule de séparation comprise.
/// Un type du protocole se sérialise toujours ; un échec compterait comme
/// un élément trop gros pour toute page.
fn item_bytes(json: serde_json::Result<Vec<u8>>) -> usize {
    json.map_or(usize::MAX, |bytes| bytes.len() + 1)
}

/// Octets d'un message en JSON, virgule de séparation comprise.
pub(crate) fn message_bytes(message: &ChatMessage) -> usize {
    item_bytes(serde_json::to_vec(message))
}

/// Octets d'un message et de ses réactions jointes dans `history`.
pub(crate) fn message_with_reactions_bytes(
    message: &ChatMessage,
    reactions: &[MessageReaction],
) -> usize {
    reactions
        .iter()
        .map(|reaction| item_bytes(serde_json::to_vec(reaction)))
        .fold(message_bytes(message), usize::saturating_add)
}

/// Octets d'une trame `history` sans message ni réaction : ce qu'il reste
/// de `MAX_PAGE_BYTES` pour les messages.
pub(crate) fn history_envelope_bytes(channel_id: ChannelId) -> usize {
    let empty = ServerMessage::History {
        channel_id,
        messages: Vec::new(),
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
    };
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Octets d'une trame `pins` sans message.
pub(crate) fn pins_envelope_bytes(channel_id: ChannelId) -> usize {
    let empty = ServerMessage::Pins {
        channel_id,
        messages: Vec::new(),
        state: HistoryState::Complete,
    };
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Octets d'une trame `search_results` sans message.
pub(crate) fn search_envelope_bytes() -> usize {
    let empty = ServerMessage::SearchResults {
        messages: Vec::new(),
        state: HistoryState::Complete,
    };
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Indices gardés d'une liste d'éléments de tailles `sizes` (en octets),
/// pour que leur somme tienne dans `budget`. Au moins un élément reste,
/// même trop gros : un message tient toujours seul dans une trame.
pub(crate) fn fit(sizes: &[usize], budget: usize, keep: Keep) -> Range<usize> {
    let mut range = 0..sizes.len();
    let total = |range: &Range<usize>| -> usize {
        sizes[range.clone()]
            .iter()
            .fold(0usize, |sum, size| sum.saturating_add(*size))
    };
    while range.len() > 1 && total(&range) > budget {
        match keep {
            Keep::Last => range.start += 1,
            Keep::First => range.end -= 1,
            Keep::Around(target) => {
                let older = target.saturating_sub(range.start);
                let newer = range.end.saturating_sub(target + 1);
                if older > newer {
                    range.start += 1;
                } else {
                    range.end -= 1;
                }
            }
        }
    }
    range
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_fits_is_kept_whole() {
        assert_eq!(fit(&[10, 10, 10], 30, Keep::Last), 0..3);
        assert_eq!(fit(&[], 30, Keep::First), 0..0);
    }

    #[test]
    fn the_far_side_goes_first() {
        // Les plus récents sont les derniers de la liste.
        assert_eq!(fit(&[10, 10, 10, 10], 25, Keep::Last), 2..4);
        assert_eq!(fit(&[10, 10, 10, 10], 25, Keep::First), 0..2);
    }

    #[test]
    fn at_least_one_message_stays() {
        assert_eq!(fit(&[100, 100], 10, Keep::Last), 1..2);
        assert_eq!(fit(&[100, 100], 10, Keep::First), 0..1);
        assert_eq!(fit(&[100, 100, 100], 10, Keep::Around(1)), 1..2);
    }

    #[test]
    fn around_keeps_the_target_and_trims_both_sides() {
        // Cible à l'indice 3 : trois avant, deux après.
        let sizes = [10; 6];
        // Le côté le plus long part d'abord, puis un côté et l'autre.
        assert_eq!(fit(&sizes, 50, Keep::Around(3)), 1..6);
        assert_eq!(fit(&sizes, 40, Keep::Around(3)), 1..5);
        assert_eq!(fit(&sizes, 30, Keep::Around(3)), 2..5);
        assert_eq!(fit(&sizes, 10, Keep::Around(3)), 3..4);
        // Cible au bord : tout part de l'autre côté.
        assert_eq!(fit(&sizes, 20, Keep::Around(0)), 0..2);
        assert_eq!(fit(&sizes, 20, Keep::Around(5)), 4..6);
    }

    #[test]
    fn the_envelope_is_counted_apart() {
        let channel = ChannelId::new(2).unwrap();
        let bytes = history_envelope_bytes(channel);
        assert!(bytes > 0 && bytes < 200, "{bytes} octets");
        let bytes = pins_envelope_bytes(channel);
        assert!(bytes > 0 && bytes < 200, "{bytes} octets");
        let bytes = search_envelope_bytes();
        assert!(bytes > 0 && bytes < 200, "{bytes} octets");
    }
}
