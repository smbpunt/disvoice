//! Nicknames that follow the identity (F278, F280), as pure logic: a
//! `nickname_changed` renames the author of every loaded message and of
//! every quoted message, and a message read before a rename but received
//! after it (known server limit) still shows the latest nickname, because
//! the nicknames received during the session win over the one the message
//! carries. The mention spans read it when the text is displayed
//! (`shown`).

use std::collections::HashMap;

use disvoice_protocol::{ChatMessage, Nickname, OnlineUser, Reply, UserId};

/// Latest nickname of each member renamed during the session, by
/// `nickname_changed`. The server never sends an older rename after a
/// newer one: the last received is the current one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Renamed(HashMap<UserId, Nickname>);

impl Renamed {
    /// `nickname_changed` received: kept as the current nickname.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        self.0.insert(user, nickname.clone());
    }

    /// Current nickname of a member renamed during the session.
    pub(crate) fn get(&self, user: UserId) -> Option<&Nickname> {
        self.0.get(&user)
    }

    /// Message received from the server: its author and its quoted author
    /// take their latest nickname, if they were renamed since it was
    /// read.
    pub(crate) fn follow(&self, message: &mut ChatMessage) {
        if self.0.is_empty() {
            return;
        }
        each_name(message, |user, nickname| {
            if let Some(current) = self.0.get(&user) {
                nickname.clone_from(current);
            }
        });
    }

    /// Online member announced by the server: the latest nickname.
    pub(crate) fn follow_user(&self, user: &mut OnlineUser) {
        if let Some(current) = self.0.get(&user.user_id) {
            user.nickname.clone_from(current);
        }
    }

    /// Messages received from the server, in a copy that follows the
    /// nicknames; `None` when nobody was renamed, to spare the copy.
    pub(crate) fn followed(&self, messages: &[ChatMessage]) -> Option<Vec<ChatMessage>> {
        if self.0.is_empty() {
            return None;
        }
        let mut copy = messages.to_vec();
        copy.iter_mut().for_each(|message| self.follow(message));
        Some(copy)
    }
}

/// A loaded message after `nickname_changed`: the author, or the author
/// of the quoted message, takes the new nickname if it is `user`.
pub(crate) fn rename(message: &mut ChatMessage, user: UserId, nickname: &Nickname) {
    each_name(message, |author, known| {
        if author == user {
            known.clone_from(nickname);
        }
    });
}

/// Each nickname a message carries next to its identity: its author's,
/// and its quoted message author's.
fn each_name(message: &mut ChatMessage, mut change: impl FnMut(UserId, &mut Nickname)) {
    change(message.author_id, &mut message.author_nickname);
    if let Some(Reply::Available {
        author_id,
        author_nickname,
        ..
    }) = &mut message.reply
    {
        change(*author_id, author_nickname);
    }
}
