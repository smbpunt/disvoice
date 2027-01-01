//! Nicknames, pictures and roles that follow the identity (F278, F280, F300,
//! F617), as pure logic: a
//! `nickname_changed` renames the author of every loaded message and of
//! every quoted message, and a message read before a rename but received
//! after it (known server limit) still shows the latest nickname, because
//! the nicknames received during the session win over the one the message
//! carries. The mention spans read it when the text is displayed
//! (`shown`).

use std::collections::HashMap;

use disvoice_protocol::{
    AvatarId, ChatMessage, MemberStanding, Nickname, OnlineUser, PlaybackEntry, Reply, RoleId,
    UserId,
};

/// Latest nickname of each member renamed during the session, by
/// `nickname_changed`, latest picture of each member who changed it, by
/// `avatar_changed` (F300), and latest highest role of each member whose
/// roles changed, by `member_roles_changed` (F617). The server never sends an older change
/// after a newer one: the last received is the current one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Renamed {
    names: HashMap<UserId, Nickname>,
    pictures: HashMap<UserId, Option<AvatarId>>,
    roles: HashMap<UserId, RoleId>,
    /// Highest role last seen of a member, on a message or when they left: for
    /// whoever is away and is in no other list. It changes no message.
    seen: HashMap<UserId, RoleId>,
}

impl Renamed {
    /// `nickname_changed` received: kept as the current nickname.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        self.names.insert(user, nickname.clone());
    }

    /// `avatar_changed` received: kept as the current picture.
    pub(crate) fn pictured(&mut self, user: UserId, avatar: Option<&AvatarId>) {
        self.pictures.insert(user, avatar.cloned());
    }

    /// `member_roles_changed` received: the highest of their roles is the one
    /// their messages show.
    pub(crate) fn ranked(&mut self, member: &MemberStanding) {
        if let Some(highest) = member.standing.roles.as_slice().first() {
            self.roles.insert(member.user_id, *highest);
        }
    }

    /// The authors of these messages have the role the server just read.
    pub(crate) fn seen_on(&mut self, messages: &[ChatMessage]) {
        let roles = messages.iter();
        let roles = roles.map(|message| (message.author_id, message.author_role));
        self.seen.extend(roles);
    }

    /// Someone leaves: their role is kept.
    pub(crate) fn left(&mut self, user: &OnlineUser) {
        if let Some(highest) = user.standing.roles.as_slice().first() {
            self.seen.insert(user.user_id, *highest);
        }
    }

    /// Highest role of a member, as last told during the session, otherwise as
    /// last seen.
    #[cfg(feature = "share")]
    pub(crate) fn role_of(&self, user: UserId) -> Option<RoleId> {
        let told = self.roles.get(&user);
        told.or_else(|| self.seen.get(&user)).copied()
    }

    /// The author of this message shows their latest highest role.
    pub(crate) fn follow_role(&self, message: &mut ChatMessage) {
        if let Some(current) = self.roles.get(&message.author_id) {
            message.author_role = *current;
        }
    }

    /// Current nickname of a member renamed during the session.
    pub(crate) fn get(&self, user: UserId) -> Option<&Nickname> {
        self.names.get(&user)
    }

    /// Message received from the server: its author and its quoted author
    /// take their latest nickname, if they were renamed since it was
    /// read, and its author their latest picture and role: a page read before
    /// an `avatar_changed` never names a former picture.
    pub(crate) fn follow(&self, message: &mut ChatMessage) {
        self.follow_role(message);
        if let Some(current) = self.pictures.get(&message.author_id) {
            message.author_avatar.clone_from(current);
        }
        if self.names.is_empty() {
            return;
        }
        each_name(message, |user, nickname| {
            if let Some(current) = self.names.get(&user) {
                nickname.clone_from(current);
            }
        });
    }

    /// Music or video received from the server: whoever asked for it takes their
    /// latest nickname.
    pub(crate) fn follow_entry(&self, entry: &mut PlaybackEntry) {
        if let Some(current) = self.names.get(&entry.requester.user_id) {
            entry.requester.nickname.clone_from(current);
        }
    }

    /// Does this music or video show a nickname that whoever asked for it no
    /// longer has?
    pub(crate) fn is_former(&self, entry: &PlaybackEntry) -> bool {
        let current = self.names.get(&entry.requester.user_id);
        current.is_some_and(|current| *current != entry.requester.nickname)
    }

    /// Online member announced by the server: the latest nickname.
    pub(crate) fn follow_user(&self, user: &mut OnlineUser) {
        if let Some(current) = self.names.get(&user.user_id) {
            user.nickname.clone_from(current);
        }
    }

    /// Messages received from the server, in a copy that follows the
    /// nicknames, the pictures and the roles; `None` when none changed, to
    /// spare the copy.
    pub(crate) fn followed(&self, messages: &[ChatMessage]) -> Option<Vec<ChatMessage>> {
        if self.names.is_empty() && self.pictures.is_empty() && self.roles.is_empty() {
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
