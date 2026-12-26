//! List of online sessions: pure logic, without task or network. Each
//! broadcast is filtered per recipient according to its scope.

use std::collections::HashMap;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, DisconnectReason, MemberCount, Nickname, OnlineUser,
    ServerMessage, UserId,
};
use tokio::sync::mpsc;

mod avatar;
mod files;
mod playback;
mod presence;
mod profile;
mod typing;
mod visibility;

pub(crate) use avatar::{AvatarChange, AvatarUpdate};
use files::FileAccess;
pub(crate) use files::FileSession;
pub(crate) use profile::{ProfileRevision, ProfileRevisions, Rename};
use typing::TypingSlots;
use visibility::{Presence, Watcher};

use super::chat::ChatEvent;
use super::conversation::{Delivery, Reader};
use super::scope::{LayoutRevision, Policies, Scope};
use crate::config::MaxUsers;
use crate::rights::{self, HistoryFloor, Viewer};
use crate::server_info::Layout;

/// Send queue of a session.
pub(crate) type Outbox = mpsc::Sender<ServerMessage>;

/// Maximum number of connected users reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("server full")]
pub(crate) struct ServerFull;

/// User of an online session, with what decides what they see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OnlineSession {
    /// User with the status chosen by their session (F284): what the others
    /// see of it is decided by `visibility::presence`, never read here.
    pub(crate) user: OnlineUser,
    /// History floor.
    pub(crate) history_floor: HistoryFloor,
    /// Reserved channel where an admin moved them (F110).
    pub(crate) guest: Option<ChannelId>,
    /// When the nickname of `user` was read from the database.
    pub(crate) nickname_revision: ProfileRevision,
    /// When the picture of `user` was read from the database.
    pub(crate) avatar_revision: ProfileRevision,
}

impl OnlineSession {
    /// Session without invitation.
    pub(crate) fn new(user: OnlineUser, history_floor: HistoryFloor) -> Self {
        Self {
            user,
            history_floor,
            guest: None,
            nickname_revision: ProfileRevision::default(),
            avatar_revision: ProfileRevision::default(),
        }
    }

    /// What this session sees.
    pub(crate) fn viewer(&self) -> Viewer {
        Viewer {
            role: self.user.role,
            history_floor: self.history_floor,
            guest: self.guest,
        }
    }
}

/// Invitation of a member in a reserved channel (F110).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GuestChange {
    /// Invited in this channel, in place of a previous invitation.
    Enter(ChannelId),
    /// End of the invitation in this channel, if they are still invited.
    Leave(ChannelId),
}

/// Result of a registration.
#[derive(Debug)]
pub(crate) struct Joined {
    /// Number assigned to the session.
    pub(crate) serial: u64,
    /// Queue of the replaced session, to warn it.
    pub(crate) replaced: Option<Outbox>,
    /// What the other sessions saw of this user before.
    pub(crate) was: Presence,
}

#[derive(Debug)]
struct Entry {
    serial: u64,
    session: OnlineSession,
    outbox: Outbox,
    /// File token, once given (F231).
    files: Option<FileAccess>,
    /// Seated in a voice channel, as the voice task announced (F286).
    in_voice: bool,
    /// Its last "typing" relayed (F327).
    typing: TypingSlots,
}

impl Entry {
    /// What `watcher` sees of this user.
    fn seen_by(&self, watcher: Watcher) -> Presence {
        let status = self.session.user.status;
        visibility::presence(status, self.in_voice, watcher)
    }
}

/// Online sessions, one per identity.
#[derive(Debug)]
pub(crate) struct Roster {
    next_serial: u64,
    entries: HashMap<UserId, Entry>,
    policies: Policies,
    /// Last layout received, to send a guest who leaves the
    /// layout without their channel.
    layout: Layout,
    /// Last number of members broadcast (F314).
    members: Option<MemberCount>,
    /// Last rename applied to each user, connected or not (F278).
    renames: HashMap<UserId, (ProfileRevision, Nickname)>,
    /// Last picture applied to each user, connected or not (F298).
    avatars: HashMap<UserId, (ProfileRevision, Option<AvatarId>)>,
}

impl Roster {
    /// Empty list, with the current channel layout.
    pub(crate) fn new(layout: &Layout) -> Self {
        Self {
            next_serial: 1,
            entries: HashMap::new(),
            policies: Policies::from_layout(layout),
            layout: layout.clone(),
            members: None,
            renames: HashMap::new(),
            avatars: HashMap::new(),
        }
    }

    /// Registers a session if there are fewer than `max_users` sessions; replaces
    /// that of the same identity, without counting in the limit.
    pub(crate) fn join(
        &mut self,
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
    ) -> Result<Joined, ServerFull> {
        let user_id = session.user.user_id;
        let already_online = self.entries.contains_key(&user_id);
        if !already_online && self.entries.len() >= max_users.get() {
            return Err(ServerFull);
        }
        let serial = self.next_serial;
        self.next_serial += 1;
        let old = self.entries.remove(&user_id);
        let was = old
            .as_ref()
            .map_or(Presence::Hidden, |old| old.seen_by(Watcher::Other));
        // The seat of the replaced session is left later, by its own end.
        let in_voice = old.as_ref().is_some_and(|old| old.in_voice);
        let entry = Entry {
            serial,
            session,
            outbox,
            files: None,
            in_voice,
            typing: TypingSlots::default(),
        };
        self.entries.insert(user_id, entry);
        let replaced = old.map(|old| old.outbox);
        Ok(Joined {
            serial,
            replaced,
            was,
        })
    }

    /// Removes session `serial` of this user and announces its departure to
    /// those who saw it; `false` if it was already replaced or removed.
    pub(crate) fn leave(&mut self, user_id: UserId, serial: u64) -> bool {
        let current = self
            .entries
            .get(&user_id)
            .is_some_and(|entry| entry.serial == serial);
        if let Some(entry) = current.then(|| self.entries.remove(&user_id)).flatten() {
            self.announce_departure(&entry);
        }
        current
    }

    /// Invites `user_id` into a reserved channel, or removes their invitation from
    /// this channel if they are still invited (F110). A guest who loses their
    /// channel receives the layout without it (`layout_changed`), like a
    /// member whose channel becomes reserved.
    pub(crate) fn set_guest(&mut self, user_id: UserId, change: GuestChange) {
        let Some(entry) = self.entries.get_mut(&user_id) else {
            return;
        };
        let guest = match change {
            GuestChange::Enter(channel) => Some(channel),
            GuestChange::Leave(channel) if entry.session.guest == Some(channel) => None,
            GuestChange::Leave(_) => return,
        };
        let lost = entry.session.guest.is_some_and(|old| Some(old) != guest);
        entry.session.guest = guest;
        if lost {
            let visible = rights::visible_layout(entry.session.viewer(), &self.layout);
            let message = ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            };
            self.send_to(user_id, message);
        }
    }

    /// Online session of this user.
    pub(crate) fn session_of(&self, user_id: UserId) -> Option<OnlineSession> {
        self.entries
            .get(&user_id)
            .map(|entry| entry.session.clone())
    }

    /// Online sessions, by ascending identifier.
    pub(crate) fn sessions(&self) -> Vec<OnlineSession> {
        let mut sessions: Vec<OnlineSession> = self
            .entries
            .values()
            .map(|entry| entry.session.clone())
            .collect();
        sessions.sort_by_key(|session| session.user.user_id);
        sessions
    }

    /// Online users that `watcher` sees, with the status shown to them, by
    /// ascending identifier (F286).
    pub(crate) fn users_for(&self, watcher: UserId) -> Vec<OnlineUser> {
        let mut users: Vec<OnlineUser> = self
            .entries
            .iter()
            .filter_map(|(user_id, entry)| {
                let seen = entry.seen_by(Watcher::of(watcher, *user_id));
                visibility::shown_user(&entry.session.user, seen)
            })
            .collect();
        users.sort_by_key(|user| user.user_id);
        users
    }

    /// Sends `message` to the session of `user_id` alone.
    pub(crate) fn send_to(&mut self, user_id: UserId, message: ServerMessage) {
        deliver(&mut self.entries, |id, _| {
            (id == user_id).then(|| message.clone())
        });
    }

    /// Warns the session of `user_id` of its disconnection, removes it and
    /// broadcasts its departure; `false` if the user is offline.
    pub(crate) fn disconnect(&mut self, user_id: UserId, reason: DisconnectReason) -> bool {
        let Some(entry) = self.entries.remove(&user_id) else {
            return false;
        };
        // The session may already be closed: it leaves anyway.
        let _ = entry
            .outbox
            .try_send(ServerMessage::Disconnected { reason });
        self.announce_departure(&entry);
        true
    }

    /// `user_disconnected` to the others, if they saw this removed entry.
    fn announce_departure(&mut self, entry: &Entry) {
        let user = &entry.session.user;
        let after = Presence::Hidden;
        if let Some(message) = visibility::announcement(user, entry.seen_by(Watcher::Other), after)
        {
            self.broadcast(Some(user.user_id), &message);
        }
    }

    /// Removes all sessions; their queues close.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Sends `message` to all sessions except `except`.
    pub(crate) fn broadcast(&mut self, except: Option<UserId>, message: &ServerMessage) {
        deliver(&mut self.entries, |id, _| {
            (Some(id) != except).then(|| message.clone())
        });
    }

    /// Sends `message` to the sessions admitted by `scope` only.
    pub(crate) fn broadcast_to(&mut self, scope: Scope, message: &ServerMessage) {
        let policies = &self.policies;
        deliver(&mut self.entries, |user_id, session| {
            policies
                .admits(user_id, session.viewer(), scope)
                .then(|| message.clone())
        });
    }

    /// Sends a created or edited chat message to the sessions that can
    /// read it, each with its quoted-message variant (F213).
    pub(crate) fn broadcast_chat(&mut self, event: ChatEvent, message: &ChatMessage) {
        let (channel, id) = (message.channel_id, message.id);
        let scope = Scope::Message { channel, id };
        let policies = &self.policies;
        deliver(&mut self.entries, |user_id, session| {
            let viewer = session.viewer();
            let policy = policies.policy(channel)?;
            policies
                .admits(user_id, viewer, scope)
                .then(|| event.server_message_for(viewer, policy, message))
        });
    }

    /// Sends an event of a conversation to those of `readers` who are
    /// online.
    pub(crate) fn deliver_to(&mut self, readers: &[Reader], delivery: &Delivery) {
        deliver(&mut self.entries, |user_id, session| {
            let reader = readers.iter().find(|reader| reader.user == user_id)?;
            Some(delivery.message_for(*reader, session.viewer()))
        });
    }

    /// New layout: each session receives `layout_changed` with
    /// only the channels it sees. A stale layout is ignored.
    pub(crate) fn publish_layout(&mut self, layout: &Layout, revision: LayoutRevision) {
        if !self.policies.update(layout, revision) {
            return;
        }
        self.layout = layout.clone();
        deliver(&mut self.entries, |_, session| {
            let visible = rights::visible_layout(session.viewer(), layout);
            Some(ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            })
        });
    }
}

/// Sends each session the message that `message_for` destines to it. A
/// session whose queue is full or closed is removed, and its departure
/// broadcast to all the others.
fn deliver<F>(entries: &mut HashMap<UserId, Entry>, message_for: F)
where
    F: Fn(UserId, &OnlineSession) -> Option<ServerMessage>,
{
    let mut failed: Vec<UserId> = entries
        .iter()
        .filter(|(id, entry)| {
            message_for(**id, &entry.session)
                .is_some_and(|message| entry.outbox.try_send(message).is_err())
        })
        .map(|(id, _)| *id)
        .collect();
    while let Some(user_id) = failed.pop() {
        let Some(entry) = entries.remove(&user_id) else {
            continue;
        };
        let seen = entry.seen_by(Watcher::Other);
        let user = &entry.session.user;
        let Some(gone) = visibility::announcement(user, seen, Presence::Hidden) else {
            continue;
        };
        failed.extend(
            entries
                .iter()
                .filter(|(_, entry)| entry.outbox.try_send(gone.clone()).is_err())
                .map(|(id, _)| *id),
        );
    }
}

#[cfg(test)]
mod tests;
