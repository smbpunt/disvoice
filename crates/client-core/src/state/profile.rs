//! Profile events in the server state (F278 to F280, F300): my nickname,
//! the server's, and the nicknames of the members renamed during the
//! session, applied to everything loaded and to what arrives afterwards;
//! the pictures changed, applied to the online list and the loaded
//! messages.

use disvoice_protocol::{
    AvatarId, ChatMessage, History, MemberCount, MentionSet, Nickname, OnlineUser, ProfileEvent,
    UserId,
};

use super::ServerState;
use super::nicknames::rename;
use super::window::Page;

impl ServerState {
    /// My nickname on this server: the one `welcome` gave, then followed
    /// by `nickname_changed` (F279).
    pub fn nickname(&self) -> &Nickname {
        &self.nickname
    }

    /// Nickname to show for the author of a message kept outside the
    /// state (pinned, search results, the bot's conversation): the latest
    /// received if the author was renamed during the session, otherwise
    /// the message's own (F280).
    pub fn author_nickname<'a>(&'a self, message: &'a ChatMessage) -> &'a Nickname {
        self.renamed
            .get(message.author_id)
            .unwrap_or(&message.author_nickname)
    }

    /// Current nickname of a member, if the state holds one: renamed
    /// during the session, online, or author of a loaded message (F280).
    #[cfg(feature = "share")]
    pub(crate) fn nickname_of(&self, user: UserId) -> Option<&Nickname> {
        self.renamed
            .get(user)
            .or_else(|| {
                let online = self.users.iter().find(|known| known.user_id == user);
                online.map(|known| &known.nickname)
            })
            .or_else(|| {
                let mut messages = self.chats.values().flat_map(|chat| chat.messages());
                let written = messages.find(|message| message.author_id == user);
                written.map(|message| &message.author_nickname)
            })
    }

    /// Parts of the profile the server enables (F305, F312): those of
    /// `welcome`, then of `profile_features_changed`.
    pub fn profile_features(&self) -> disvoice_protocol::ProfileFeatures {
        self.profile_features
    }

    /// Number of members, ever connected, bans included (F314): that of
    /// `welcome`, then of `member_count_changed`; `None` while I do not see the
    /// members (F602).
    pub fn member_count(&self) -> Option<MemberCount> {
        self.member_count
    }

    /// Profile event: the nickname, the status, the enabled parts and the
    /// number of members touch the state; the other events are followed
    /// by the model.
    pub(super) fn profile_event(&mut self, event: &ProfileEvent) {
        match event {
            ProfileEvent::NicknameChanged { user_id, nickname } => {
                self.nickname_changed(*user_id, nickname);
            }
            ProfileEvent::StatusChanged { user_id, status } => {
                // An unknown member stays unknown: only `user_connected`
                // adds one (F286).
                for known in self
                    .users
                    .iter_mut()
                    .filter(|known| known.user_id == *user_id)
                {
                    known.status = *status;
                }
            }
            ProfileEvent::ProfileFeaturesChanged { features } => {
                self.profile_features = *features;
            }
            ProfileEvent::MemberCountChanged { count } => self.member_count = Some(*count),
            ProfileEvent::AvatarChanged { user_id, avatar } => {
                self.avatar_changed(*user_id, avatar.as_ref());
            }
            ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::ProfileModerated { .. }
            | ProfileEvent::Profile { .. } => {}
        }
    }

    /// A member is renamed: the online list, the loaded messages, the
    /// quoted messages, the queues and my own nickname follow, without
    /// reloading (F280).
    fn nickname_changed(&mut self, user: UserId, nickname: &Nickname) {
        self.renamed.renamed(user, nickname);
        if user == self.me {
            self.nickname.clone_from(nickname);
        }
        for known in self.users.iter_mut().filter(|known| known.user_id == user) {
            known.nickname.clone_from(nickname);
        }
        for chat in self.chats.values_mut() {
            chat.each_message_mut(|message| rename(message, user, nickname));
        }
        self.conversations.renamed(user, nickname);
        self.follow_requesters();
    }

    /// A member's picture changed (F300): the online list and the loaded
    /// messages follow, without reloading, and so do the messages loaded
    /// later.
    fn avatar_changed(&mut self, user: UserId, avatar: Option<&AvatarId>) {
        self.renamed.pictured(user, avatar);
        for known in self.users.iter_mut().filter(|known| known.user_id == user) {
            known.avatar = avatar.cloned();
        }
        for chat in self.chats.values_mut() {
            chat.each_message_mut(|message| {
                if message.author_id == user {
                    message.author_avatar = avatar.cloned();
                }
            });
        }
        self.conversations.pictured(user, avatar);
    }

    /// Someone connects; their nickname follows a rename received
    /// before the announcement.
    pub(super) fn user_connected(&mut self, user: &OnlineUser) {
        let mut user = user.clone();
        self.renamed.follow_user(&mut user);
        self.users.retain(|known| known.user_id != user.user_id);
        self.users.push(user);
        self.users.sort_by_key(|known| known.user_id);
    }

    /// Edited message, its authors following the renames.
    pub(super) fn message_edited(&mut self, message: &ChatMessage) {
        let me = self.me;
        let mut message = message.clone();
        self.renamed.follow(&mut message);
        self.admit(&mut message);
        self.conversations.message_edited(&message);
        self.chat_mut(message.channel_id).edited(message, me);
    }

    /// History page, taken only if it is the expected one (F214), its
    /// authors following the renames; the pinned messages it names are those
    /// of the whole place (F218).
    pub(super) fn history_page(&mut self, page: &History) {
        let messages = &page.messages;
        self.renamed.seen_on(messages);
        let mut followed = self.renamed.followed(messages);
        if messages
            .iter()
            .any(|message| message.mentions == MentionSet::Everyone)
        {
            let admitted = followed.get_or_insert_with(|| messages.to_vec());
            admitted.iter_mut().for_each(|message| self.admit(message));
        }
        let messages = followed.as_deref().unwrap_or(messages);
        let chat = self.chat_mut(page.channel_id);
        chat.pins_named(&page.pins);
        chat.page_received(Page {
            messages,
            older: page.older,
            newer: page.newer,
        });
    }

    /// The whole view is refreshed: the online list read by the server
    /// may predate a rename already received.
    pub(super) fn follow_renamed_users(&mut self) {
        for user in &mut self.users {
            self.renamed.follow_user(user);
        }
    }
}
