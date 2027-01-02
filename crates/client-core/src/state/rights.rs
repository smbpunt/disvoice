//! What I may do on a server, read here and nowhere else in the client: a
//! right of the server ([`ServerState::may`]), an action in a place of chat
//! or voice ([`ServerState::may_in`]), a gesture on a member
//! ([`ServerState::may_on`]) or on a message ([`ServerState::may_on_message`]). The rest of the client reads a role or
//! a channel policy only to show it, which `tests/rights_in_one_place.rs`
//! checks.
//!
//! The rights of the server are those that it gives me ([`Access`]), and what I
//! may do in a channel comes with the channel (F604). They only hide or grey
//! what the server would refuse: it checks everything again and stays the
//! judge. What is not a right stays with the caller: the connection, a feature
//! switched off, a member who is not there.

#![cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]

use disvoice_protocol::{
    Access, ChannelAction as Listed, ChannelId, ChatMessage, Protection, RoleId, RoleInfo,
    RoleKind, RolesView, ServerRight as GivenRight, Standing, UserId,
};

use super::ServerState;
use super::controls::Entry;
use super::places::PlaceInfo;

#[cfg(test)]
pub(crate) mod fixtures;

/// Right on the whole server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ServerRight {
    /// Act on the messages of others in the channels.
    ModerateMessages,
    /// Act on the voice, the videos and the queues of others, see who watches
    /// a share and a queue from outside, speak with priority.
    ModerateVoice,
    /// Kick, ban, correct a nickname or a profile.
    ManageMembers,
    /// Import, rename and remove the GIFs of the library.
    ManageGifs,
    /// Create, rename, move and delete the channels and their categories.
    ManageChannels,
    /// Give some of the roles and take them away; which ones, and whose:
    /// [`MemberGesture::GiveRole`].
    GiveRoles,
    /// See the members and write to them in private (F602, F603).
    SeeMembers,
    /// What stays with the admins: the roles themselves, the settings of the
    /// channels and of the server, its storage, its theme, its picture.
    Administer,
}

/// Action in a place: a channel, or one of my conversations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ChannelAction {
    /// Write, reply, edit my message.
    Write,
    /// Add a reaction; taking mine back is always possible.
    React,
    /// Send files and GIFs.
    SendFiles,
    /// Mention `@all`.
    MentionEveryone,
    /// Share a screen or a window.
    ShareScreen,
    /// Turn my webcam on.
    TurnWebcamOn,
    /// Launch music or a video.
    LaunchPlayback,
    /// Control the music or the video of others, and order the queue.
    ControlPlayback,
    /// Pin a message.
    Pin,
    /// Unpin a message.
    Unpin,
    /// Remove an emoji that others put on a message.
    ClearReaction,
}

/// Gesture on a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MemberGesture {
    /// Cut or restore their microphone.
    Mute,
    /// Move them to another voice channel, or remove them from voice.
    MoveVoice,
    /// Stop their share.
    StopShare,
    /// Turn their webcam off.
    StopWebcam,
    /// Kick them.
    Kick,
    /// Ban them.
    Ban,
    /// Change their nickname.
    Rename,
    /// Remove their tagline, a link or their picture.
    CleanProfile,
    /// Give them this role.
    GiveRole(RoleId),
    /// Take this role away from them.
    TakeRole(RoleId),
}

/// Gesture on a message, mine or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MessageGesture {
    /// Delete it.
    Delete,
    /// Remove the preview of its link.
    RemovePreview,
}

impl ServerRight {
    /// Do my roles give the right? For what is told before it enters the
    /// state; anywhere else, [`ServerState::may`].
    pub(crate) fn given_by(self, roles: &RolesView) -> bool {
        let right = match self {
            Self::ModerateMessages => GivenRight::ModerateMessages,
            Self::ModerateVoice => GivenRight::ModerateVoice,
            Self::ManageMembers => GivenRight::ManageMembers,
            Self::ManageGifs => GivenRight::ManageGifs,
            Self::ManageChannels => GivenRight::ManageChannels,
            Self::GiveRoles => GivenRight::GiveRoles,
            Self::SeeMembers => GivenRight::SeeMembers,
            Self::Administer => return is_admin(roles),
        };
        match &roles.access {
            Access::Admin { .. } => true,
            Access::Member { rights, .. } => rights.as_slice().contains(&right),
            Access::Unknown => false,
        }
    }
}

fn is_admin(roles: &RolesView) -> bool {
    match roles.access {
        Access::Admin { .. } => true,
        Access::Member { .. } | Access::Unknown => false,
    }
}

impl ServerState {
    /// Do I have this right on the server?
    pub(crate) fn may(&self, right: ServerRight) -> bool {
        right.given_by(&self.roles)
    }

    /// May I do this in `place`?
    pub(crate) fn may_in(&self, place: ChannelId, action: ChannelAction) -> bool {
        match action {
            // In a direct message, as long as it is not closed.
            ChannelAction::Write => {
                self.is_open_to(place, Listed::Write, || self.takes_more(place))
            }
            ChannelAction::React => {
                self.is_open_to(place, Listed::React, || self.takes_more(place))
            }
            // Every participant who writes in private (F317, F603), whatever the
            // channels say.
            ChannelAction::SendFiles => self.is_open_to(place, Listed::SendFiles, || {
                self.may(ServerRight::SeeMembers)
            }),
            ChannelAction::MentionEveryone => self.is_listed(place, Listed::MentionEveryone),
            ChannelAction::ShareScreen => self.is_listed(place, Listed::Share),
            ChannelAction::TurnWebcamOn => self.is_listed(place, Listed::Webcam),
            ChannelAction::LaunchPlayback => self.is_listed(place, Listed::Launch),
            // From outside the channel, the admins only (F606).
            ChannelAction::ControlPlayback => {
                let inside = self.active_voice_channel() == Some(place);
                self.is_admin() || (inside && self.is_listed(place, Listed::Control))
            }
            // A participant of a conversation pins like the others (F316),
            // while it takes more.
            ChannelAction::Pin => {
                if self.in_conversation(place) {
                    self.takes_more(place)
                } else {
                    self.may(ServerRight::ModerateMessages)
                }
            }
            // Even in a closed direct message, but not for a visitor (F603).
            ChannelAction::Unpin => {
                let needed = if self.in_conversation(place) {
                    ServerRight::SeeMembers
                } else {
                    ServerRight::ModerateMessages
                };
                self.may(needed)
            }
            ChannelAction::ClearReaction => self.moderates_messages(place),
        }
    }

    /// May I do this to `member`? Nothing to myself. What protects them is only
    /// known here of whoever is connected; of the others, see
    /// [`may_on_known`](Self::may_on_known).
    pub(crate) fn may_on(&self, member: UserId, gesture: MemberGesture) -> bool {
        self.may_on_known(member, None, gesture)
    }

    /// The same, `told` being what a profile says of the roles of the member,
    /// for whoever is not connected.
    pub(crate) fn may_on_known(
        &self,
        member: UserId,
        told: Option<&Standing>,
        gesture: MemberGesture,
    ) -> bool {
        let mine = member == self.user_id();
        match gesture {
            MemberGesture::Mute
            | MemberGesture::MoveVoice
            | MemberGesture::StopShare
            | MemberGesture::StopWebcam => {
                let protected = self.is_protected((member, told), &[Protection::Admin]);
                !mine
                    && !protected
                    && self.may(ServerRight::ModerateVoice)
                    && self.reaches_in_voice(member)
            }
            MemberGesture::Kick
            | MemberGesture::Ban
            | MemberGesture::Rename
            | MemberGesture::CleanProfile => {
                let stopped_by = [Protection::Admin, Protection::ManageMembers];
                let protected = self.is_protected((member, told), &stopped_by);
                !mine && !protected && self.may(ServerRight::ManageMembers)
            }
            MemberGesture::GiveRole(role) => {
                let protected = self.is_protected((member, told), &[Protection::Admin]);
                !mine && !protected && self.hands(role)
            }
            MemberGesture::TakeRole(role) => {
                let stopped_by = [Protection::Admin, Protection::GiveRoles];
                let protected = self.is_protected((member, told), &stopped_by);
                !mine && !protected && self.hands(role)
            }
        }
    }

    /// May I do this to a message, mine or not? In a conversation, to mine
    /// only: nobody moderates it.
    pub(crate) fn may_on_message(&self, message: &ChatMessage, gesture: MessageGesture) -> bool {
        match gesture {
            MessageGesture::Delete | MessageGesture::RemovePreview => {
                let mine = message.author_id == self.user_id();
                let protected = self.shows_admin(message.author_role) && !self.is_admin();
                mine || (!protected && self.moderates_messages(message.channel_id))
            }
        }
    }

    /// The roles that I may give to `member`, but those of `told`, what is known
    /// of them; the highest first.
    pub(crate) fn roles_to_give<'a>(
        &'a self,
        member: UserId,
        told: &'a Standing,
    ) -> impl Iterator<Item = &'a RoleInfo> {
        self.roles.list.as_slice().iter().filter(move |role| {
            let held = told.roles.as_slice().contains(&role.id);
            !held && self.may_on_known(member, Some(told), MemberGesture::GiveRole(role.id))
        })
    }

    /// Is it a role that I may give and take away (F594)? The server tells a
    /// non-admin which ones. Nobody gives that of the visitors nor everybody's.
    fn hands(&self, role: RoleId) -> bool {
        match &self.roles.access {
            Access::Admin { .. } => {
                let mut known = self.roles.list.as_slice().iter();
                known.any(|known| {
                    known.id == role && matches!(known.kind, RoleKind::Admin | RoleKind::Custom)
                })
            }
            Access::Member { may_give, .. } => may_give.as_slice().contains(&role),
            Access::Unknown => false,
        }
    }

    /// Does one of these protect this member from me?
    fn is_protected(
        &self,
        (member, told): (UserId, Option<&Standing>),
        protections: &[Protection],
    ) -> bool {
        let user = self.users().iter().find(|user| user.user_id == member);
        let standing = user.map(|user| &user.standing).or(told);
        let protects = |kind: &Protection| standing.is_some_and(|standing| standing.has(*kind));
        !self.is_admin() && protections.iter().any(protects)
    }

    /// Is it the admins' role, the highest one, always shown first?
    fn shows_admin(&self, role: RoleId) -> bool {
        let mut known = self.roles.list.as_slice().iter();
        known.any(|known| known.id == role && known.kind == RoleKind::Admin)
    }

    /// Only the admins act on whoever is out of the voice channels that they
    /// see (F600).
    fn reaches_in_voice(&self, member: UserId) -> bool {
        let channel = self
            .voice_channel_of(member)
            .filter(|id| self.is_listed(*id, Listed::View));
        self.is_admin() || channel.is_some()
    }

    fn is_admin(&self) -> bool {
        is_admin(&self.roles)
    }

    /// Do I manage this group? Without the right to see the members, its manager
    /// keeps the title and can only leave it (F603).
    pub(crate) fn manages(&self, group: ChannelId) -> bool {
        let group = self.conversations().get(group);
        group.is_some_and(|group| group.managed_by(self.user_id()))
            && self.may(ServerRight::SeeMembers)
    }

    fn in_conversation(&self, place: ChannelId) -> bool {
        matches!(self.place(place), Some(PlaceInfo::Conversation(_)))
    }

    /// Is the composer of `place` there, and not replaced (F332, F336, F603,
    /// F605)?
    fn takes_more(&self, place: ChannelId) -> bool {
        self.entry(place) == Entry::Open
    }

    /// Nobody moderates a conversation, an admin included (F326).
    fn moderates_messages(&self, place: ChannelId) -> bool {
        !self.in_conversation(place) && self.may(ServerRight::ModerateMessages)
    }

    /// Does the server say that I do it in this channel or, `place` being one of
    /// my conversations, is it `taken` there?
    fn is_open_to(&self, place: ChannelId, action: Listed, taken: impl Fn() -> bool) -> bool {
        match self.place(place) {
            Some(PlaceInfo::Channel(_)) => self.is_listed(place, action),
            Some(PlaceInfo::Conversation(_)) => taken(),
            None => false,
        }
    }

    /// Does the server say that I do it in this channel (F604)? A guest does not
    /// see theirs (F110).
    fn is_listed(&self, channel: ChannelId, action: Listed) -> bool {
        let channel = self.channel(channel);
        channel.is_some_and(|info| info.can.contains(action))
    }
}
