//! Scope of a broadcast and channel policy known to the registry:
//! pure logic. Who receives what is decided by the functions of `rights`.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use crate::rights::{self, ChannelPolicy, Ownership, Viewer};
use crate::server_info::Layout;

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
    /// The sessions that list the offline members and the bans
    /// (`members_changed`, F584).
    Members,
}

/// Policy of each channel, kept up to date at each new layout.
///
/// A deleted channel keeps its last policy: its last events
/// (voice departures) stay filtered as before. A channel never seen is
/// shown to nobody.
#[derive(Debug, Default)]
pub(crate) struct Policies {
    channels: HashMap<ChannelId, ChannelPolicy>,
}

impl Policies {
    /// Takes over the policy of each channel of `layout`.
    pub(crate) fn update(&mut self, layout: &Layout) {
        for channel in &layout.channels {
            self.channels.insert(channel.id, ChannelPolicy::of(channel));
        }
    }

    /// Known policy of this channel.
    pub(crate) fn policy(&self, channel: ChannelId) -> Option<ChannelPolicy> {
        self.channels.get(&channel).copied()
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
                        rights::can_see_watchers(viewer, share, channel, policy.audience)
                    })
            }
            Scope::Message { channel, id } => self
                .channels
                .get(&channel)
                .is_some_and(|policy| rights::can_read_message(viewer, *policy, id)),
            Scope::Chat(channel) => self
                .channels
                .get(&channel)
                .is_some_and(|policy| rights::can_read_chat(viewer, *policy)),
            Scope::Storage => rights::sees_storage(viewer.powers),
            Scope::PreviewSettings => rights::sees_preview_settings(viewer.powers),
            Scope::PlaybackStatus => rights::playback::sees_playback_status(viewer.powers),
            Scope::Members => rights::members::sees_members(viewer.powers),
        }
    }

    fn sees_voice(&self, viewer: Viewer, channel: ChannelId) -> bool {
        self.channels
            .get(&channel)
            .is_some_and(|policy| rights::can_see_voice(viewer, channel, policy.audience))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use crate::rights::Powers;
    use disvoice_protocol::{
        ChannelAudience, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Position,
    };

    fn channel(id: u64, audience: ChannelAudience, history: HistoryMode) -> ChannelInfo {
        ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        }
    }

    fn viewer(powers: Powers, floor: u64) -> Viewer {
        Viewer::new(powers, HistoryFloor::new(floor))
    }

    fn policies(layout: &Layout) -> Policies {
        let mut policies = Policies::default();
        policies.update(layout);
        policies
    }

    fn other() -> UserId {
        UserId::new(99).unwrap()
    }

    fn layout(reserved: ChannelAudience) -> Layout {
        Layout {
            categories: Vec::new(),
            channels: vec![
                channel(1, ChannelAudience::Everyone, HistoryMode::SinceJoin),
                channel(2, reserved, HistoryMode::Full),
            ],
        }
    }

    #[test]
    fn scopes_follow_the_rights_of_each_viewer() {
        let policies = policies(&layout(ChannelAudience::Admins));
        let (member, admin) = (viewer(Powers::member(), 5), viewer(Powers::admin(), 5));
        let public = ChannelId::new(1).unwrap();
        let reserved = ChannelId::new(2).unwrap();
        let message = |channel, id| Scope::Message {
            channel,
            id: MessageId::new(id).unwrap(),
        };
        assert!(policies.admits(other(), member, Scope::Everyone));
        assert!(policies.admits(other(), member, Scope::Channel(public)));
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
        assert!(policies.admits(other(), admin, Scope::Channel(reserved)));
        // Floor: since arrival in channel 1, full in channel 2.
        assert!(!policies.admits(other(), member, message(public, 5)));
        assert!(policies.admits(other(), member, message(public, 6)));
        assert!(!policies.admits(other(), member, message(reserved, 1)));
        assert!(policies.admits(other(), admin, message(reserved, 1)));
        // Guest of the reserved channel: its voice, not its chat (F110).
        let guest = Viewer {
            guest: Some(reserved),
            ..member
        };
        assert!(policies.admits(other(), guest, Scope::Channel(reserved)));
        assert!(!policies.admits(other(), guest, message(reserved, 9)));
        // Chat of a channel, whatever the floor; storage: admins only.
        assert!(policies.admits(other(), member, Scope::Chat(public)));
        assert!(!policies.admits(other(), member, Scope::Chat(reserved)));
        assert!(!policies.admits(other(), guest, Scope::Chat(reserved)));
        assert!(policies.admits(other(), admin, Scope::Chat(reserved)));
        assert!(!policies.admits(other(), member, Scope::Storage));
        assert!(policies.admits(other(), admin, Scope::Storage));
        assert!(!policies.admits(other(), member, Scope::PreviewSettings));
        assert!(policies.admits(other(), admin, Scope::PreviewSettings));
        assert!(!policies.admits(other(), member, Scope::PlaybackStatus));
        assert!(policies.admits(other(), admin, Scope::PlaybackStatus));
        assert!(!policies.admits(other(), member, Scope::Members));
        assert!(policies.admits(other(), admin, Scope::Members));
    }

    #[test]
    fn unknown_channels_reach_nobody_and_deleted_ones_keep_their_policy() {
        let mut policies = policies(&layout(ChannelAudience::Admins));
        let member = viewer(Powers::member(), 0);
        let unknown = ChannelId::new(9).unwrap();
        assert!(!policies.admits(other(), member, Scope::Channel(unknown)));
        policies.update(&Layout::default());
        let reserved = ChannelId::new(2).unwrap();
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
        policies.update(&layout(ChannelAudience::Everyone));
        assert!(policies.admits(other(), member, Scope::Channel(reserved)));
        policies.update(&Layout::default());
        assert!(policies.admits(other(), member, Scope::Channel(reserved)));
    }

    /// Whoever loses access to the channel learns their own departure, and only
    /// once if they still see it (layout not yet received, race).
    #[test]
    fn departures_reach_the_leaving_user_exactly_once() {
        let policies = policies(&layout(ChannelAudience::Admins));
        let reserved = ChannelId::new(2).unwrap();
        let (leaving, member) = (UserId::new(7).unwrap(), viewer(Powers::member(), 0));
        let departure = Scope::Departure {
            channel: reserved,
            user: leaving,
        };
        assert!(policies.admits(leaving, member, departure));
        assert!(!policies.admits(other(), member, departure));
        assert!(policies.admits(other(), viewer(Powers::admin(), 0), departure));
        assert!(policies.admits(leaving, viewer(Powers::admin(), 0), departure));
    }

    /// F440: only the present user receives it, and no longer once the
    /// channel is hidden from them.
    #[test]
    fn present_scope_reaches_that_user_only_while_they_see_the_channel() {
        let policies = policies(&layout(ChannelAudience::Admins));
        let (present, member) = (UserId::new(7).unwrap(), viewer(Powers::member(), 0));
        let scope = |channel| Scope::Present {
            channel: ChannelId::new(channel).unwrap(),
            user: present,
        };
        assert!(policies.admits(present, member, scope(1)));
        assert!(!policies.admits(other(), member, scope(1)));
        assert!(!policies.admits(other(), viewer(Powers::admin(), 0), scope(1)));
        assert!(!policies.admits(present, member, scope(2)));
        let guest = Viewer {
            guest: ChannelId::new(2).ok(),
            ..member
        };
        assert!(policies.admits(present, guest, scope(2)));
    }

    /// F460: the sharer and the admins, or the only one of them it is for.
    #[test]
    fn watchers_reach_the_sharer_and_the_admins_only() {
        let policies = policies(&layout(ChannelAudience::Admins));
        let [sharer, admin] = [7, 8].map(|id| UserId::new(id).unwrap());
        let scope = |channel, reader| Scope::Watchers {
            channel: ChannelId::new(channel).unwrap(),
            sharer,
            reader,
        };
        let reached = |scope| {
            [
                (sharer, Powers::member()),
                (admin, Powers::admin()),
                (other(), Powers::member()),
            ]
            .map(|(user, powers)| policies.admits(user, viewer(powers, 0), scope))
        };
        assert_eq!(reached(scope(1, None)), [true, true, false]);
        assert_eq!(reached(scope(2, None)), [false, true, false]);
        assert_eq!(reached(scope(9, None)), [false, false, false], "unknown");
        assert_eq!(reached(scope(1, Some(admin))), [false, true, false]);
        assert_eq!(reached(scope(1, Some(other()))), [false, false, false]);
    }
}
