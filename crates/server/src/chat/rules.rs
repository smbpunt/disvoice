//! Règles du chat en logique pure : nombre de messages d'une page
//! d'historique (F32) et non-lus (F35, F56).

use disvoice_protocol::{ChatMessage, HistoryState, MessageId};

/// Découpe une page d'historique. `rows` contient au plus `size + 1`
/// messages, du plus récent au plus ancien : le message en trop prouve
/// qu'il en reste de plus anciens.
pub(crate) fn page(mut rows: Vec<ChatMessage>, size: usize) -> (Vec<ChatMessage>, HistoryState) {
    if rows.len() > size {
        rows.truncate(size);
        (rows, HistoryState::More)
    } else {
        (rows, HistoryState::Complete)
    }
}

/// Nouveau « dernier message lu » : le pointeur n'avance que vers des
/// messages plus récents ; `None` s'il ne change pas.
pub(crate) fn advance_read(current: Option<MessageId>, read: MessageId) -> Option<MessageId> {
    match current {
        Some(current) if current >= read => None,
        Some(_) | None => Some(read),
    }
}

/// Un message compte-t-il comme non lu pour `reader` ? Ses propres messages
/// ne comptent jamais, ni ceux antérieurs à son arrivée (sous `floor`),
/// quel que soit le réglage d'historique du canal (F56). SQLite applique la
/// même règle dans sa requête de comptage ; les deux stockages passent les
/// mêmes scénarios de test.
#[cfg(test)]
pub(crate) fn is_unread(
    message: MessageId,
    author: disvoice_protocol::UserId,
    reader: disvoice_protocol::UserId,
    last_read: Option<MessageId>,
    floor: crate::rights::HistoryFloor,
) -> bool {
    author != reader && floor.admits(message) && last_read.is_none_or(|last| message > last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{ChannelId, MessageBody, Nickname, Timestamp, UserId};

    fn message(id: u64) -> ChatMessage {
        ChatMessage {
            mentions: disvoice_protocol::MentionSet::none(),
            id: MessageId::new(id).unwrap(),
            channel_id: ChannelId::new(1).unwrap(),
            author_id: UserId::new(1).unwrap(),
            author_nickname: Nickname::new("alice").unwrap(),
            body: MessageBody::new("salut").unwrap(),
            created_at: Timestamp(0),
            edited_at: None,
            reply: None,
            pin: disvoice_protocol::PinState::Unpinned,
        }
    }

    fn id(value: u64) -> MessageId {
        MessageId::new(value).unwrap()
    }

    #[test]
    fn extra_row_means_more_history() {
        let rows: Vec<_> = (1..=4).rev().map(message).collect();
        let (messages, state) = page(rows.clone(), 3);
        assert_eq!(messages, rows[..3]);
        assert_eq!(state, HistoryState::More);
        let (messages, state) = page(rows.clone(), 4);
        assert_eq!(messages, rows);
        assert_eq!(state, HistoryState::Complete);
        assert_eq!(page(Vec::new(), 50).1, HistoryState::Complete);
    }

    #[test]
    fn read_pointer_only_moves_forward() {
        assert_eq!(advance_read(None, id(3)), Some(id(3)));
        assert_eq!(advance_read(Some(id(3)), id(5)), Some(id(5)));
        assert_eq!(advance_read(Some(id(5)), id(3)), None);
        assert_eq!(advance_read(Some(id(5)), id(5)), None);
    }

    #[test]
    fn unread_ignores_own_already_read_and_older_messages() {
        use crate::rights::HistoryFloor;
        let (me, other) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
        let none = HistoryFloor::default();
        assert!(is_unread(id(4), other, me, None, none));
        assert!(is_unread(id(4), other, me, Some(id(3)), none));
        assert!(!is_unread(id(3), other, me, Some(id(3)), none));
        assert!(!is_unread(id(9), me, me, None, none));
        // Antérieur à l'arrivée : jamais non lu (F56).
        let floor = HistoryFloor::new(4);
        assert!(!is_unread(id(4), other, me, None, floor));
        assert!(is_unread(id(5), other, me, None, floor));
    }
}
