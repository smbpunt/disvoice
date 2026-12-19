//! Nicknames that follow the identity in the state (F279, F280).

use disvoice_protocol::{MentionSet, MentionedUsers, ProfileEvent, QuotedContent, Reply};

use super::*;

fn nickname(text: &str) -> Nickname {
    Nickname::new(text).unwrap()
}

fn renamed(user: u64, text: &str) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::NicknameChanged {
        user_id: id(user),
        nickname: nickname(text),
    })
}

/// Message of `author` that quotes message 1 of user 2, read with the
/// old nicknames.
fn reply(value: u64, author: u64) -> ChatMessage {
    let mut message = message(value, 1, author);
    message.reply = Some(Reply::Available {
        message_id: id(1),
        author_id: id(2),
        author_nickname: nickname("auteur"),
        content: QuotedContent::text(MessageBody::new("question").unwrap()),
    });
    message
}

fn authors(state: &ServerState) -> Vec<(String, Option<String>)> {
    state
        .messages(id(1))
        .into_iter()
        .map(|message| {
            let quoted = match &message.reply {
                Some(Reply::Available {
                    author_nickname, ..
                }) => Some(author_nickname.to_string()),
                Some(Reply::Unavailable) | None => None,
            };
            (message.author_nickname.to_string(), quoted)
        })
        .collect()
}

/// F280: a rename reaches the online list, the loaded messages, the
/// quoted messages and the last mention kept whole; mine reaches my
/// nickname.
#[test]
fn a_rename_follows_everything_loaded() {
    let mut welcome = welcome();
    welcome.server.users.push(user(2, Role::Member));
    let mut state = ServerState::from_welcome(&welcome);
    assert_eq!(state.nickname().as_str(), "moi");
    let page = HistoryPage {
        messages: vec![reply(3, 4), message(1, 1, 2)],
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::Complete,
    };
    state.add_history(id(1), &page);
    let mut mention = message(5, 1, 2);
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![id(1)]).unwrap(),
    };
    state.apply(&ServerMessage::MessageCreated { message: mention });

    state.apply(&renamed(2, "Bobby"));
    assert_eq!(
        authors(&state),
        [
            ("Bobby".to_owned(), None),
            ("auteur".to_owned(), Some("Bobby".to_owned())),
            ("Bobby".to_owned(), None),
        ]
    );
    let last = state.last_unread_mention(id(1)).unwrap();
    assert_eq!(last.author_nickname.as_str(), "Bobby");
    let online = state.users().iter().find(|known| known.user_id == id(2));
    assert_eq!(online.unwrap().nickname.as_str(), "Bobby");
    assert_eq!(state.nickname().as_str(), "moi");

    state.apply(&renamed(1, "Moi"));
    assert_eq!(state.nickname().as_str(), "Moi");
}

/// Known server limit: a message or a page read before a rename may
/// arrive after it with the old nickname; the client shows the nickname
/// it holds, received later.
#[test]
fn a_message_read_before_a_rename_shows_the_latest_nickname() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&renamed(2, "Bobby"));
    state.apply(&renamed(1, "Moi"));
    state.apply(&ServerMessage::MessageCreated {
        message: message(5, 1, 2),
    });
    state.apply(&ServerMessage::MessageCreated {
        message: reply(6, 4),
    });
    let older = HistoryPage {
        messages: vec![message(1, 1, 2)],
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::Complete,
    };
    state.add_history(id(1), &older);
    let mut edited = message(5, 1, 2);
    edited.edited_at = Some(Timestamp(9));
    state.apply(&ServerMessage::MessageEdited { message: edited });
    assert_eq!(
        authors(&state),
        [
            ("Bobby".to_owned(), None),
            ("Bobby".to_owned(), None),
            ("auteur".to_owned(), Some("Bobby".to_owned())),
        ]
    );
    let mut late = user(2, Role::Member);
    late.nickname = nickname("auteur");
    state.apply(&ServerMessage::UserConnected { user: late });
    let online = state.users().iter().find(|known| known.user_id == id(2));
    assert_eq!(online.unwrap().nickname.as_str(), "Bobby");

    // A refreshed view keeps my nickname and the renames received.
    let mut server = welcome().server;
    let mut stale = user(2, Role::Member);
    stale.nickname = nickname("auteur");
    server.users.push(stale);
    state.apply(&ServerMessage::ViewRefreshed { server });
    let online = state.users().iter().find(|known| known.user_id == id(2));
    assert_eq!(online.unwrap().nickname.as_str(), "Bobby");
    assert_eq!(state.nickname().as_str(), "Moi");
    let page = HistoryPage {
        messages: vec![message(1, 1, 2)],
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::Complete,
    };
    state.add_history(id(1), &page);
    assert_eq!(authors(&state), [("Bobby".to_owned(), None)]);
}

/// F300: a page read before an `avatar_changed` and received after it
/// names the latest picture, never the former one (which would be asked
/// for and refused).
#[test]
fn a_page_read_before_a_new_picture_shows_the_latest() {
    let avatar = |id: &str| disvoice_protocol::AvatarId::new(id).unwrap();
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&ServerMessage::Profile(ProfileEvent::AvatarChanged {
        user_id: id(2),
        avatar: Some(avatar("new")),
    }));
    let mut stale = message(1, 1, 2);
    stale.author_avatar = Some(avatar("old"));
    let mut other = message(2, 1, 3);
    other.author_avatar = Some(avatar("own"));
    let page = HistoryPage {
        messages: vec![stale.clone(), other],
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::Complete,
    };
    state.add_history(id(1), &page);
    let pictures: Vec<_> = state
        .messages(id(1))
        .into_iter()
        .map(|message| {
            message
                .author_avatar
                .as_ref()
                .map(|a| a.as_str().to_owned())
        })
        .collect();
    assert_eq!(pictures, [Some("new".to_owned()), Some("own".to_owned())]);
    stale.id = id(3);
    state.apply(&ServerMessage::MessageCreated { message: stale });
    let created = state.messages(id(1)).into_iter().find(|m| m.id == id(3));
    assert_eq!(created.unwrap().author_avatar, Some(avatar("new")));
}
