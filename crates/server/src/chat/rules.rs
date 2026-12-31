//! Chat rules in pure logic: number of messages of a history
//! page (F32) and unread counts (F35, F56).

use disvoice_protocol::{HistoryState, MessageId};

/// Splits a page (of history, of conversations…). `rows` contains at most
/// `size + 1` elements, from newest to oldest: the extra element proves
/// that older ones remain.
pub(crate) fn page<T>(mut rows: Vec<T>, size: usize) -> (Vec<T>, HistoryState) {
    if rows.len() > size {
        rows.truncate(size);
        (rows, HistoryState::More)
    } else {
        (rows, HistoryState::Complete)
    }
}

/// New "last read message": the pointer only advances towards
/// more recent messages; `None` if it does not change.
pub(crate) fn advance_read(current: Option<MessageId>, read: MessageId) -> Option<MessageId> {
    match current {
        Some(current) if current >= read => None,
        Some(_) | None => Some(read),
    }
}

/// Does a message count as unread for `reader`? Their own messages
/// never count, nor those predating their arrival (under `floor`),
/// whatever the history setting of the channel (F56), nor the note of a
/// playback (F540). SQLite applies the same rule in its counting query; both
/// storages pass the same test scenarios.
#[cfg(test)]
pub(crate) fn is_unread(
    message: MessageId,
    note: Option<&disvoice_protocol::PlaybackNote>,
    author: disvoice_protocol::UserId,
    reader: disvoice_protocol::UserId,
    last_read: Option<MessageId>,
    floor: crate::rights::HistoryFloor,
) -> bool {
    note.is_none()
        && author != reader
        && floor.admits(message)
        && last_read.is_none_or(|last| message > last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{ChannelId, ChatMessage, MessageBody, Nickname, Timestamp, UserId};

    fn message(id: u64) -> ChatMessage {
        ChatMessage {
            mentions: disvoice_protocol::MentionSet::none(),
            id: MessageId::new(id).unwrap(),
            channel_id: ChannelId::new(1).unwrap(),
            author_id: UserId::new(1).unwrap(),
            author_role: disvoice_protocol::RoleId::new(4).unwrap(),
            author_nickname: Nickname::new("alice").unwrap(),
            author_avatar: None,
            content: disvoice_protocol::MessageContent::text(MessageBody::new("salut").unwrap()),
            created_at: Timestamp(0),
            edited_at: None,
            reply: None,
            pin: disvoice_protocol::PinState::Unpinned,
            link_preview: None,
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
        assert_eq!(
            page(Vec::<ChatMessage>::new(), 50).1,
            HistoryState::Complete
        );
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
        assert!(is_unread(id(4), None, other, me, None, none));
        assert!(is_unread(id(4), None, other, me, Some(id(3)), none));
        assert!(!is_unread(id(3), None, other, me, Some(id(3)), none));
        assert!(!is_unread(id(9), None, me, me, None, none));
        // Predating the arrival: never unread (F56).
        let floor = HistoryFloor::new(4);
        assert!(!is_unread(id(4), None, other, me, None, floor));
        assert!(is_unread(id(5), None, other, me, None, floor));
        // The note of a playback: never unread (F540).
        let note = disvoice_protocol::PlaybackNote::Entry(disvoice_protocol::EntryNote {
            media: disvoice_protocol::PlaybackMedia::Video,
            video_id: disvoice_protocol::VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: disvoice_protocol::PreviewTitle::new("Un titre").unwrap(),
            outcome: disvoice_protocol::PlaybackOutcome::Launched,
        });
        assert!(!is_unread(id(4), Some(&note), other, me, None, none));
    }
}
