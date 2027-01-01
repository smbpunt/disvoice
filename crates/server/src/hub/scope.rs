//! Scope of a broadcast and channel policy known to the registry:
//! pure logic. Who receives what is decided by the functions of `rights`.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use crate::rights::{self, Accesses, ChannelPolicy, Ownership, RightsTable, Viewer};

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
/// A deleted channel keeps its last policy, as long as the roles have the same
/// ranks, which it is made of: its last events (voice departures) stay filtered
/// as before. A channel never seen is shown to nobody.
#[derive(Debug, Default)]
pub(crate) struct Policies {
    channels: HashMap<ChannelId, ChannelPolicy>,
    /// Since when everyone reads each channel, of the same table: nobody reads
    /// what is left of a deleted channel (F608).
    access: Arc<Accesses>,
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
            Scope::Members => rights::members::sees_members(viewer.powers),
        }
    }

    fn sees_voice(&self, viewer: Viewer, channel: ChannelId) -> bool {
        self.channels
            .get(&channel)
            .is_some_and(|policy| rights::can_see_voice(viewer, channel, policy))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::channel_settings::OwnSettings;
    use crate::channel_settings::fixtures::{channel, open_layout, reserved, with_history};
    use crate::rights::Powers;
    use crate::rights::fixtures::Rank;
    use crate::rights::table_since;
    use crate::server_info::Layout;
    use disvoice_protocol::{ChannelType, HistoryMode};

    fn viewer(powers: Powers) -> Viewer {
        Viewer::new(powers)
    }

    /// The policies after each of these layouts, one replacing the other; a
    /// member and an admin whose floor is 5 in the channels they see.
    fn policies(layouts: &[Layout]) -> Policies {
        let ranks = [(99, Rank::Member), (98, Rank::Admin)];
        let mut policies = Policies::default();
        let mut before = Arc::new(RightsTable::default());
        for (number, layout) in (1..).zip(layouts) {
            let after = table_since(number, &ranks, layout.clone(), &[(99, 5), (98, 5)]);
            policies.update(&before, &after);
            before = after;
        }
        policies
    }

    fn other() -> UserId {
        UserId::new(99).unwrap()
    }

    /// An admin.
    fn chief() -> UserId {
        UserId::new(98).unwrap()
    }

    /// Channel 1 open to everyone, and channel 2 with these settings, whose
    /// history is read whole.
    fn layout(own: OwnSettings) -> Layout {
        let full = with_history(own, HistoryMode::Full);
        open_layout(vec![
            channel(1, ChannelType::Text, OwnSettings::default()),
            channel(2, ChannelType::Text, full),
        ])
    }

    #[test]
    fn scopes_follow_the_rights_of_each_viewer() {
        let policies = policies(&[layout(reserved())]);
        let (member, admin) = (viewer(Powers::member()), viewer(Powers::admin()));
        let public = ChannelId::new(1).unwrap();
        let reserved = ChannelId::new(2).unwrap();
        let message = |channel, id| Scope::Message {
            channel,
            id: MessageId::new(id).unwrap(),
        };
        assert!(policies.admits(other(), member, Scope::Everyone));
        assert!(policies.admits(other(), member, Scope::Channel(public)));
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
        assert!(policies.admits(chief(), admin, Scope::Channel(reserved)));
        // Floor: since arrival in channel 1, full in channel 2.
        assert!(!policies.admits(other(), member, message(public, 5)));
        assert!(policies.admits(other(), member, message(public, 6)));
        assert!(!policies.admits(other(), member, message(reserved, 1)));
        assert!(policies.admits(chief(), admin, message(reserved, 1)));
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
        assert!(policies.admits(chief(), admin, Scope::Chat(reserved)));
        assert!(!policies.admits(other(), member, Scope::Storage));
        assert!(policies.admits(chief(), admin, Scope::Storage));
        assert!(!policies.admits(other(), member, Scope::PreviewSettings));
        assert!(policies.admits(chief(), admin, Scope::PreviewSettings));
        assert!(!policies.admits(other(), member, Scope::PlaybackStatus));
        assert!(policies.admits(chief(), admin, Scope::PlaybackStatus));
        assert!(!policies.admits(other(), member, Scope::Members));
        assert!(policies.admits(chief(), admin, Scope::Members));
    }

    #[test]
    fn unknown_channels_reach_nobody_and_deleted_ones_keep_their_policy() {
        let member = viewer(Powers::member());
        let unknown = ChannelId::new(9).unwrap();
        let hidden = ChannelId::new(2).unwrap();
        let (closed, opened) = (layout(reserved()), layout(OwnSettings::default()));
        let none = open_layout(Vec::new());
        let gone = policies(&[closed.clone(), none.clone()]);
        assert!(!gone.admits(other(), member, Scope::Channel(unknown)));
        assert!(!gone.admits(other(), member, Scope::Channel(hidden)));
        let gone = policies(&[closed, opened, none]);
        assert!(gone.admits(other(), member, Scope::Channel(hidden)));
    }

    /// Whoever loses access to the channel learns their own departure, and only
    /// once if they still see it (layout not yet received, race).
    #[test]
    fn departures_reach_the_leaving_user_exactly_once() {
        let policies = policies(&[layout(reserved())]);
        let reserved = ChannelId::new(2).unwrap();
        let (leaving, member) = (UserId::new(7).unwrap(), viewer(Powers::member()));
        let departure = Scope::Departure {
            channel: reserved,
            user: leaving,
        };
        assert!(policies.admits(leaving, member, departure));
        assert!(!policies.admits(other(), member, departure));
        assert!(policies.admits(other(), viewer(Powers::admin()), departure));
        assert!(policies.admits(leaving, viewer(Powers::admin()), departure));
    }

    /// F440: only the present user receives it, and no longer once the
    /// channel is hidden from them.
    #[test]
    fn present_scope_reaches_that_user_only_while_they_see_the_channel() {
        let policies = policies(&[layout(reserved())]);
        let (present, member) = (UserId::new(7).unwrap(), viewer(Powers::member()));
        let scope = |channel| Scope::Present {
            channel: ChannelId::new(channel).unwrap(),
            user: present,
        };
        assert!(policies.admits(present, member, scope(1)));
        assert!(!policies.admits(other(), member, scope(1)));
        assert!(!policies.admits(other(), viewer(Powers::admin()), scope(1)));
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
        let policies = policies(&[layout(reserved())]);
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
            .map(|(user, powers)| policies.admits(user, viewer(powers), scope))
        };
        assert_eq!(reached(scope(1, None)), [true, true, false]);
        assert_eq!(reached(scope(2, None)), [false, true, false]);
        assert_eq!(reached(scope(9, None)), [false, false, false], "unknown");
        assert_eq!(reached(scope(1, Some(admin))), [false, true, false]);
        assert_eq!(reached(scope(1, Some(other()))), [false, false, false]);
    }
}
