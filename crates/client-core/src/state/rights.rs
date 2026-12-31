//! What I may do on a server, read here and nowhere else in the client: a
//! right of the server ([`ServerState::may`]), an action in a place of chat
//! or voice ([`ServerState::may_in`]), a gesture on a member
//! ([`ServerState::may_on`]) or on a message ([`ServerState::may_on_message`]). The rest of the client reads a role or
//! a channel policy only to show it, which `tests/rights_in_one_place.rs`
//! checks.
//!
//! The rights of the server are those that it gives me ([`Access`]); the
//! channels still have the policies of before (T269). They only hide or grey
//! what the server would refuse: it checks everything again and stays the
//! judge. What is not a right stays with the caller: the connection, a feature
//! switched off, a member who is not there.

#![cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]

use disvoice_protocol::{
    Access, ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChatMessage, FilePolicy,
    PlaybackPolicy, Protection, RoleId, RoleKind, RolesView, ServerRight as GivenRight,
    SharePolicy, Standing, UserId,
};

use super::ServerState;
use super::controls::Entry;
use super::places::PlaceInfo;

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
    /// What stays with the admins: the administration page, the settings of
    /// the server, its storage, its theme, its picture.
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
    /// Give them a role, or take it away.
    GiveRole,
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
            Self::Administer => return is_admin(roles),
        };
        match &roles.access {
            Access::Admin { .. } => true,
            Access::Member { rights, .. } => rights.as_slice().contains(&right),
        }
    }
}

fn is_admin(roles: &RolesView) -> bool {
    match roles.access {
        Access::Admin { .. } => true,
        Access::Member { .. } => false,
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
            // Two rights in V1.16: a caller asks for the one it needs. Today
            // both stop only where a direct message is closed.
            ChannelAction::Write | ChannelAction::React => self.takes_more(place),
            ChannelAction::SendFiles => match self.place(place) {
                Some(PlaceInfo::Channel(info)) => self.files_allowed(info.files),
                // Every participant, whatever the channels say (F317).
                Some(PlaceInfo::Conversation(_)) => true,
                None => false,
            },
            ChannelAction::MentionEveryone => !self.in_conversation(place) && self.is_admin(),
            ChannelAction::ShareScreen => match self.channel(place).map(|info| info.kind) {
                Some(ChannelKind::Voice { share, .. }) => self.video_allowed(share),
                Some(ChannelKind::Text) | None => false,
            },
            ChannelAction::TurnWebcamOn => match self.channel(place).map(|info| info.kind) {
                Some(ChannelKind::Voice { webcam, .. }) => self.video_allowed(webcam),
                Some(ChannelKind::Text) | None => false,
            },
            ChannelAction::LaunchPlayback => self
                .channel(place)
                .is_some_and(|info| self.launch_allowed(info)),
            ChannelAction::ControlPlayback => self.is_admin(),
            // A participant of a conversation pins like the others (F316),
            // while it takes more.
            ChannelAction::Pin => {
                if self.in_conversation(place) {
                    self.takes_more(place)
                } else {
                    self.may(ServerRight::ModerateMessages)
                }
            }
            ChannelAction::Unpin => {
                self.in_conversation(place) || self.may(ServerRight::ModerateMessages)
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
            // The only choice for now is to be an admin or not (T272).
            MemberGesture::GiveRole => !mine && self.is_admin(),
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
            .and_then(|id| self.channel(id));
        self.is_admin() || channel.is_some_and(|info| self.sees(info))
    }

    /// Do I see it, otherwise than as a guest (F110)?
    fn sees(&self, info: &ChannelInfo) -> bool {
        match info.audience {
            ChannelAudience::Everyone => true,
            ChannelAudience::Admins => self.is_admin(),
        }
    }

    fn is_admin(&self) -> bool {
        is_admin(&self.roles)
    }

    fn in_conversation(&self, place: ChannelId) -> bool {
        matches!(self.place(place), Some(PlaceInfo::Conversation(_)))
    }

    /// Is the composer of `place` there, and not replaced (F332, F336)?
    fn takes_more(&self, place: ChannelId) -> bool {
        self.entry(place) == Entry::Open
    }

    /// Nobody moderates a conversation, an admin included (F326).
    fn moderates_messages(&self, place: ChannelId) -> bool {
        !self.in_conversation(place) && self.may(ServerRight::ModerateMessages)
    }

    /// F236.
    fn files_allowed(&self, policy: FilePolicy) -> bool {
        match policy {
            FilePolicy::Everyone => true,
            FilePolicy::Admins => self.is_admin(),
            FilePolicy::Nobody => false,
        }
    }

    /// F119, F469.
    fn video_allowed(&self, policy: SharePolicy) -> bool {
        match policy {
            SharePolicy::Everyone => true,
            SharePolicy::Admins => self.is_admin(),
            SharePolicy::Nobody => false,
        }
    }

    /// F541. A guest of a reserved channel launches nothing there.
    fn launch_allowed(&self, info: &ChannelInfo) -> bool {
        let ChannelKind::Voice { playback, .. } = info.kind else {
            return false;
        };
        self.sees(info)
            && match playback {
                PlaybackPolicy::Everyone => true,
                PlaybackPolicy::Admins => self.is_admin(),
                PlaybackPolicy::Nobody => false,
            }
    }
}
