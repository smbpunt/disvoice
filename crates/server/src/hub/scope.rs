//! Scope of a broadcast and channel policy known to the registry:
//! pure logic. Who receives what is decided by the functions of `rights`.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use crate::rights::members::{ListChange, hears};
use crate::rights::{
    self, Accesses, Acquaintance, ChannelPolicy, Met, Ownership, Powers, RightsTable, Roles,
    Traces, Viewer, acquaintance,
};

/// To whom a broadcast is addressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// All sessions (users, server name…).
    Everyone,
    /// The sessions that see this channel and its voice (presences, shares),
    /// guest included (F110).
    Channel(ChannelId),
    /// Departure from voice (F136): the sessions that see this channel, plus
    /// that of the user who leaves, once even if they
    /// still see the channel.
    Departure {
        /// Channel left.
        channel: ChannelId,
        /// User who leaves.
        user: UserId,
    },
    /// This user alone, unless the channel was just hidden from them: who
    /// speaks in the channel they are in (F171), with priority or not (F440),
    /// what a channel plays (F543).
    Present {
        /// Voice channel.
        channel: ChannelId,
        /// User told.
        user: UserId,
    },
    /// Who watches a share (F460): its sharer and those who moderate the
    /// voice, those who see the channel.
    Watchers {
        /// Voice channel of the share.
        channel: ChannelId,
        /// Whose share.
        sharer: UserId,
        /// Only this user, if they are among them.
        reader: Option<UserId>,
    },
    /// The sessions that can read this message (chat).
    Message {
        /// Channel of the message.
        channel: ChannelId,
        /// Message concerned.
        id: MessageId,
    },
    /// The sessions that read the chat of this channel, whatever their
    /// history floor (`history_reset`).
    Chat(ChannelId),
    /// The sessions that see the storage: admins (`storage_alert`).
    Storage,
    /// The sessions that manage the link previews: admins
    /// (`link_preview_settings`, F398).
    PreviewSettings,
    /// The sessions that manage the music and videos: admins
    /// (`playback_status`, F546).
    PlaybackStatus,
    /// The sessions that list the offline members and the bans, for which this
    /// changed something (`members_changed`, F584).
    Members(MembersNews),
    /// The sessions that may read the card of this member (`profile_changed`,
    /// F602).
    Card(UserId),
    /// The sessions that see this member, in the list or in voice
    /// (`server_mute_changed`, F602).
    Seen(Person),
}

/// Someone, connected or not, as the others may see them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Person {
    /// Who.
    pub(crate) user: UserId,
    /// Their voice channel.
    pub(crate) seat: Option<ChannelId>,
}

impl Person {
    /// This user, wherever they are.
    fn away(user: UserId) -> Self {
        Self { user, seat: None }
    }
}

/// What changed in the lists of the members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MembersNews {
    /// A role, or someone of the staff.
    Any,
    /// Some members, none of the staff.
    Strangers,
    /// Who is of the staff.
    Staff,
    /// The roles of this member.
    Roles(UserId),
    /// The ban of this member, or of an identity that never came.
    Ban(Option<UserId>),
}

impl MembersNews {
    fn for_whoever(self, knows: impl Fn(UserId) -> Acquaintance) -> ListChange {
        match self {
            Self::Any => ListChange::Any,
            Self::Strangers => ListChange::Strangers,
            Self::Staff => ListChange::Staff,
            Self::Roles(member) => ListChange::Member(knows(member)),
            Self::Ban(member) => ListChange::Ban(member.map_or(Acquaintance::Stranger, knows)),
        }
    }
}

/// Policy of each channel, kept up to date at each new layout.
///
/// A deleted channel keeps its last policy, as long as the roles have the same
/// ranks, which it is made of: its last events (voice departures) stay filtered
/// as before. A channel never seen is shown to nobody.
#[derive(Debug, Default)]
pub(crate) struct Policies {
    channels: HashMap<ChannelId, ChannelPolicy>,
    /// Since when everyone reads each channel, of the same table: nobody reads
    /// what is left of a deleted channel (F608).
    access: Arc<Accesses>,
    /// Who has which roles, of the same table.
    roles: Arc<Roles>,
}

impl Policies {
    /// Takes over the policy of each channel of `rights`, which replace `before`.
    pub(crate) fn update(&mut self, before: &RightsTable, rights: &RightsTable) {
        if !rights.roles().ranked_like(before.roles()) {
            self.channels.clear();
        }
        let current = rights.channels().iter();
        let current = current.map(|(channel, rules)| (channel.id, rules.policy));
        self.channels.extend(current);
        self.access = Arc::clone(rights.access());
        self.roles = rights.shared_roles();
    }

    /// What this identity may do, connected or not; nothing if it is unknown.
    pub(crate) fn powers_of(&self, user: UserId) -> Powers {
        self.roles.powers_of(user).unwrap_or(Powers::NONE)
    }

    /// What the session of `reader` learns of `person` (F602), who can be read
    /// where `traces` say: every message that names someone goes through here.
    pub(crate) fn acquaintance(
        &self,
        (reader, viewer): (UserId, Viewer),
        person: Person,
        traces: Option<&Traces>,
    ) -> Acquaintance {
        let rank = self.powers_of(person.user);
        self.acquaintance_of((reader, viewer), (person, rank), traces)
    }

    /// The same, of someone who may or might do this.
    pub(crate) fn acquaintance_of(
        &self,
        (reader, viewer): (UserId, Viewer),
        (person, rank): (Person, Powers),
        traces: Option<&Traces>,
    ) -> Acquaintance {
        let seat = person.seat;
        let met = Met {
            in_voice: seat.is_some_and(|channel| self.sees_voice(viewer, channel)),
            read: traces.is_some_and(|traces| {
                traces.are_read_by((reader, viewer), |channel| self.policy(channel, reader))
            }),
        };
        acquaintance((reader, viewer.powers), (person.user, rank), met)
    }

    /// Known policy of this channel, as `user` reaches it.
    pub(crate) fn policy(&self, channel: ChannelId, user: UserId) -> Option<ChannelPolicy> {
        let policy = self.channels.get(&channel)?;
        Some(policy.reached(self.access.since(channel, user)))
    }

    /// Must the session of `user`, seen as `viewer`, receive a
    /// broadcast of this scope?
    pub(crate) fn admits(&self, user: UserId, viewer: Viewer, scope: Scope) -> bool {
        match scope {
            Scope::Everyone => true,
            Scope::Channel(channel) => self.sees_voice(viewer, channel),
            Scope::Departure {
                channel,
                user: leaving,
            } => user == leaving || self.sees_voice(viewer, channel),
            Scope::Present {
                channel,
                user: present,
            } => user == present && self.sees_voice(viewer, channel),
            Scope::Watchers {
                channel,
                sharer,
                reader,
            } => {
                let share = Ownership::of(user, sharer);
                reader.is_none_or(|reader| reader == user)
                    && self.channels.get(&channel).is_some_and(|policy| {
                        rights::can_see_watchers(viewer, share, channel, policy)
                    })
            }
            Scope::Message { channel, id } => self
                .policy(channel, user)
                .is_some_and(|policy| rights::can_read_message(viewer, policy, id)),
            Scope::Chat(channel) => self
                .channels
                .get(&channel)
                .is_some_and(|policy| rights::can_read_chat(viewer, *policy)),
            Scope::Storage => rights::sees_storage(viewer.powers),
            Scope::PreviewSettings => rights::sees_preview_settings(viewer.powers),
            Scope::PlaybackStatus => rights::playback::sees_playback_status(viewer.powers),
            Scope::Members(news) => {
                let knows =
                    |target: UserId| self.acquaintance((user, viewer), Person::away(target), None);
                hears(viewer.powers, news.for_whoever(knows))
            }
            Scope::Card(target) => self
                .acquaintance((user, viewer), Person::away(target), None)
                .is_known(),
            Scope::Seen(person) => self.acquaintance((user, viewer), person, None).is_seen(),
        }
    }

    /// Does this session see the voice of this channel?
    pub(crate) fn sees_voice(&self, viewer: Viewer, channel: ChannelId) -> bool {
        self.channels
            .get(&channel)
            .is_some_and(|policy| rights::can_see_voice(viewer, channel, policy))
    }
}

#[cfg(test)]
mod tests;
