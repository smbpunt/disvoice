//! List of online sessions: pure logic, without task or network. Each
//! broadcast is filtered per recipient according to its scope.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, DisconnectReason, MemberCount, Nickname, OnlineUser,
    ServerMessage, UserId,
};
use tokio::sync::mpsc;

mod avatar;
mod entries;
mod files;
mod follow;
mod playback;
mod presence;
mod profile;
mod stand;
mod surroundings;
mod typing;
mod visibility;

pub(crate) use avatar::{AvatarChange, AvatarUpdate};
use entries::Entries;
use files::FileAccess;
pub(crate) use files::FileSession;
pub(crate) use profile::{ProfileRevision, ProfileRevisions, Rename};
use stand::{Stand, deliver, told};
use typing::TypingSlots;
use visibility::{Presence, Watcher};

use super::chat::ChatEvent;
use super::conversation::{Delivery, Reader};
use super::scope::{Policies, Scope};
use super::sightings::{OfflineMembers, Sighting};
use crate::config::MaxUsers;
use crate::rights::{self, Powers, RightsTable, Viewer};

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
    /// What they may do, as the registry last learned it; nothing before their
    /// session is in.
    pub(crate) powers: Powers,
    /// Reserved channel where an admin moved them (F110).
    pub(crate) guest: Option<ChannelId>,
    /// When the nickname of `user` was read from the database.
    pub(crate) nickname_revision: ProfileRevision,
    /// When the picture of `user` was read from the database.
    pub(crate) avatar_revision: ProfileRevision,
}

impl OnlineSession {
    /// Session without invitation.
    pub(crate) fn new(user: OnlineUser) -> Self {
        Self {
            user,
            powers: Powers::NONE,
            guest: None,
            nickname_revision: ProfileRevision::default(),
            avatar_revision: ProfileRevision::default(),
        }
    }

    /// What this session sees.
    pub(crate) fn viewer(&self) -> Viewer {
        Viewer {
            powers: self.powers,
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
    /// Where the other sessions could see this user before.
    pub(crate) was: Option<Stand>,
}

#[derive(Debug)]
struct Entry {
    serial: u64,
    session: OnlineSession,
    outbox: Outbox,
    /// File token, once given (F231).
    files: Option<FileAccess>,
    /// Voice channel where they sit, as the voice task announced (F286).
    seat: Option<ChannelId>,
    /// Its last "typing" relayed (F327).
    typing: TypingSlots,
}

impl Entry {
    /// What `watcher` sees of this user.
    fn seen_by(&self, watcher: Watcher) -> Presence {
        let status = self.session.user.status;
        visibility::presence(status, self.seat.is_some(), watcher)
    }
}

/// Online sessions, one per identity.
#[derive(Debug, Default)]
pub(crate) struct Roster {
    /// Number of the last session registered.
    last_serial: u64,
    entries: Entries,
    policies: Policies,
    /// The last rights received: who has which roles, and the channels.
    rights: Arc<RightsTable>,
    /// Last number of members broadcast (F314).
    members: Option<MemberCount>,
    /// Last rename applied to each user, connected or not (F278).
    renames: HashMap<UserId, (ProfileRevision, Nickname)>,
    /// Last picture applied to each user, connected or not (F298).
    avatars: HashMap<UserId, (ProfileRevision, Option<AvatarId>)>,
}

impl Roster {
    /// Registers a session if there are fewer than `max_users` sessions; replaces
    /// that of the same identity, without counting in the limit.
    pub(crate) fn join(
        &mut self,
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
    ) -> Result<Joined, ServerFull> {
        let user_id = session.user.user_id;
        let old = self.entries.get(user_id);
        if old.is_none() && self.entries.len() >= max_users.get() {
            return Err(ServerFull);
        }
        self.last_serial += 1;
        let serial = self.last_serial;
        let was = old.map(Entry::stand);
        // The seat of the replaced session is left later, by its own end.
        let seat = old.and_then(|old| old.seat);
        let entry = Entry {
            serial,
            session,
            outbox,
            files: None,
            seat,
            typing: TypingSlots::default(),
        };
        let replaced = self.entries.insert(entry).map(|old| old.outbox);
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
            .get(user_id)
            .is_some_and(|entry| entry.serial == serial);
        if let Some(entry) = current.then(|| self.entries.remove(user_id)).flatten() {
            self.announce_departure(&entry);
        }
        current
    }

    /// Invites `user_id` into a reserved channel, or removes their invitation from
    /// this channel if they are still invited (F110). A guest who loses their
    /// channel receives the layout without it (`layout_changed`), like a
    /// member whose channel becomes reserved.
    pub(crate) fn set_guest(&mut self, user_id: UserId, change: GuestChange) {
        let Some(entry) = self.entries.get(user_id) else {
            return;
        };
        let guest = match change {
            GuestChange::Enter(channel) => Some(channel),
            GuestChange::Leave(channel) if entry.session.guest == Some(channel) => None,
            GuestChange::Leave(_) => return,
        };
        let lost = entry.session.guest.is_some_and(|old| Some(old) != guest);
        let around = self.surroundings(user_id);
        if let Some(entry) = self.entries.get_mut(user_id) {
            entry.session.guest = guest;
        }
        if lost {
            let visible = rights::visible_layout(self.viewer_of(user_id), self.rights.channels());
            let message = ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            };
            self.send_to(user_id, message);
        }
        self.tell_surroundings(user_id, &around);
    }

    /// Online session of this user.
    pub(crate) fn session_of(&self, user_id: UserId) -> Option<OnlineSession> {
        self.entries.get(user_id).map(|entry| entry.session.clone())
    }

    /// Online sessions, by ascending identifier.
    pub(crate) fn sessions(&self) -> Vec<OnlineSession> {
        let mut sessions: Vec<OnlineSession> = self
            .entries
            .iter()
            .map(|(_, entry)| entry.session.clone())
            .collect();
        sessions.sort_by_key(|session| session.user.user_id);
        sessions
    }

    /// What `user` sees: their session, otherwise what their roles show them.
    fn viewer_of(&self, user: UserId) -> Viewer {
        let entry = self.entries.get(user);
        entry.map_or_else(
            || Viewer::new(self.policies.powers_of(user)),
            |entry| entry.session.viewer(),
        )
    }

    /// Online users that `watcher` sees, with what is shown to them, by
    /// ascending identifier (F286, F602).
    pub(crate) fn users_for(&self, watcher: UserId) -> Vec<OnlineUser> {
        let reader = (watcher, self.viewer_of(watcher));
        let mut users: Vec<OnlineUser> = self
            .entries
            .iter()
            .filter_map(|(_, entry)| {
                let (watcher, seen) = entry.stand().seen_by(&self.policies, reader);
                visibility::shown_user(&entry.session.user, watcher, seen)
            })
            .collect();
        users.sort_by_key(|user| user.user_id);
        users
    }

    /// Sends `message` to the session of `user_id` alone.
    pub(crate) fn send_to(&mut self, user_id: UserId, message: ServerMessage) {
        deliver(&mut self.entries, &self.policies, |id, _| {
            (id == user_id).then(|| message.clone())
        });
    }

    /// Closes the session of `user_id` without a reason to give.
    fn close(&mut self, user_id: UserId) {
        if let Some(entry) = self.entries.remove(user_id) {
            self.announce_departure(&entry);
        }
    }

    /// Warns the session of `user_id` of its disconnection, removes it and
    /// broadcasts its departure; `false` if the user is offline.
    pub(crate) fn disconnect(&mut self, user_id: UserId, reason: DisconnectReason) -> bool {
        let Some(entry) = self.entries.remove(user_id) else {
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
        self.tell_change(&entry.session.user, (Some(entry.stand()), None));
    }

    /// Tells each of the others what changes for them of `user`, who stood
    /// before and now stands so.
    fn tell_change(&mut self, user: &OnlineUser, stands: (Option<Stand>, Option<Stand>)) {
        let policies = &self.policies;
        deliver(&mut self.entries, policies, |reader, session| {
            let reader = (reader, session.viewer());
            (reader.0 != user.user_id)
                .then(|| told(policies, reader, user, stands))
                .flatten()
        });
    }

    /// Removes all sessions; their queues close.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Who came or left since the last call, in order, and whether anyone is
    /// offline because of it (F586).
    pub(crate) fn take_sightings(&mut self) -> (Vec<Sighting>, OfflineMembers) {
        self.entries.take_sightings()
    }

    /// Sends `message` to all sessions except `except`.
    pub(crate) fn broadcast(&mut self, except: Option<UserId>, message: &ServerMessage) {
        deliver(&mut self.entries, &self.policies, |id, _| {
            (Some(id) != except).then(|| message.clone())
        });
    }

    /// Sends `message` to the sessions admitted by `scope` only.
    pub(crate) fn broadcast_to(&mut self, scope: Scope, message: &ServerMessage) {
        let policies = &self.policies;
        deliver(&mut self.entries, &self.policies, |user_id, session| {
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
        deliver(&mut self.entries, &self.policies, |user_id, session| {
            let viewer = session.viewer();
            let policy = policies.policy(channel, user_id)?;
            policies
                .admits(user_id, viewer, scope)
                .then(|| event.server_message_for(viewer, policy, message))
        });
    }

    /// Sends an event of a conversation to those of `readers` who are
    /// online.
    pub(crate) fn deliver_to(&mut self, readers: &[Reader], delivery: &Delivery) {
        deliver(&mut self.entries, &self.policies, |user_id, session| {
            let reader = readers.iter().find(|reader| reader.user == user_id)?;
            Some(delivery.message_for(*reader, session.viewer()))
        });
    }
}

#[cfg(test)]
mod tests;
