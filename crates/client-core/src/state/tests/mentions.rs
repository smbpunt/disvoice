//! Mentions of the state: personal and `@all` counted apart.

use super::*;

/// F152: `@nickname` and `@all` mentions counted apart, from
/// the snapshot then live; the badges keep their total.
#[test]
fn personal_and_everyone_mentions_are_counted_apart() {
    use disvoice_protocol::{MentionSet, MentionedUsers};
    let mut welcome = welcome();
    welcome.server.unread = vec![UnreadCount {
        channel_id: id(2),
        count: 4,
        mentions: 1,
        everyone_mentions: 2,
        replies: 0,
    }];
    let mut state = ServerState::from_welcome(&welcome);
    let channel = id(2);
    assert_eq!(state.unread_personal_mentions(channel), 1);
    assert_eq!(state.unread_everyone_mentions(channel), 2);
    assert_eq!(state.unread_mentions(channel), 3);
    let mut personal = message(90, 2, 2);
    personal.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![id(1)]).unwrap(),
    };
    let mut loud = message(91, 2, 2);
    loud.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageCreated {
        message: personal.clone(),
    });
    state.apply(&ServerMessage::MessageCreated { message: loud });
    assert_eq!(state.unread_personal_mentions(channel), 2);
    assert_eq!(state.unread_everyone_mentions(channel), 3);
    assert_eq!(state.total_unread_mentions(), 5);
    // Edited by an admin into `@all`, the message changes counter.
    personal.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageEdited { message: personal });
    assert_eq!(state.unread_personal_mentions(channel), 1);
    assert_eq!(state.unread_everyone_mentions(channel), 4);
    state.mark_read(channel, id(91));
    assert_eq!(state.unread_mentions(channel), 0);
}
