//! What the avatars on screen read (F300): the loaded messages near the
//! visible zone of a thread, an online member by identifier, and the
//! order of the members column (F183); the members who leave or change role.

#[cfg(feature = "share")]
use disvoice_protocol::{ChannelId, ChatMessage, MessageId};
use disvoice_protocol::{OnlineUser, Role, UserId};

use super::ServerState;

impl ServerState {
    pub(super) fn user_left(&mut self, user_id: UserId) {
        self.users.retain(|known| known.user_id != user_id);
        self.voice.left(user_id);
        self.videos_of_left(user_id);
    }

    pub(super) fn role_changed(&mut self, user_id: UserId, role: Role) {
        if user_id == self.me {
            self.role = role;
        }
        if let Some(user) = self.users.iter_mut().find(|user| user.user_id == user_id) {
            user.role = role;
        }
        self.follow_queues_told(user_id);
    }
}

#[cfg(feature = "share")]
impl ServerState {
    /// The messages of `channel` drawn (`drawn`, sorted) and around them:
    /// see [`super::window::MessageWindow::near`].
    pub(crate) fn rows_near(
        &self,
        channel: ChannelId,
        drawn: &[MessageId],
        rows: (usize, usize),
    ) -> Vec<&ChatMessage> {
        self.chats
            .get(&channel)
            .map(|chat| chat.window().near(drawn, rows))
            .unwrap_or_default()
    }

    /// The online member `user`, if they are (the list is kept by
    /// identifier).
    pub(crate) fn online_user(&self, user: UserId) -> Option<&OnlineUser> {
        let index = self
            .users
            .binary_search_by_key(&user, |known| known.user_id)
            .ok()?;
        self.users.get(index)
    }

    /// The online members in the order of their column (F183): by
    /// nickname ignoring case, then by identifier.
    pub(crate) fn column(&self) -> Vec<&OnlineUser> {
        let mut members: Vec<&OnlineUser> = self.users.iter().collect();
        members
            .sort_by_cached_key(|member| (member.nickname.as_str().to_lowercase(), member.user_id));
        members
    }
}

/// The online list of a `welcome`, by identifier.
pub(super) fn by_id(users: &[OnlineUser]) -> Vec<OnlineUser> {
    let mut users = users.to_vec();
    users.sort_by_key(|known| known.user_id);
    users
}
