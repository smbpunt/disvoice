//! What the server says of my direct messages beyond the conversations
//! (F335 to F340): the members I blocked, whether I refuse new direct
//! messages, and what the server enables; then the composer of a place,
//! open or replaced (F332, F336). The server stays the judge: these
//! change only by `welcome`, the `ack` of my own request, or an event of
//! the server.

use std::collections::BTreeSet;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, ConversationKind, ConversationState, DirectPolicy,
    DirectRequest, FeatureState, MessageContent, ServerFeatures, UserId,
};

use super::ServerState;
use super::places::PlaceInfo;
use super::rights::{ChannelAction, ServerRight};

/// My controls on a server, as the server last said them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DirectControls {
    /// Members I blocked (F335).
    blocked: BTreeSet<UserId>,
    /// Do I refuse new direct messages (F339)?
    policy: DirectPolicy,
    /// What the server enables (F340).
    features: ServerFeatures,
}

impl DirectControls {
    /// None of mine yet, with what the server enables (a snapshot).
    pub(super) fn served(features: ServerFeatures) -> Self {
        Self {
            features,
            ..Self::default()
        }
    }

    /// Those of `welcome`.
    pub(super) fn new(blocked: &[UserId], policy: DirectPolicy, features: ServerFeatures) -> Self {
        Self {
            blocked: blocked.iter().copied().collect(),
            policy,
            features,
        }
    }
}

/// A choice of mine the server acknowledged: the state takes it only
/// then (F335, F339).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectChoice {
    /// I block this member.
    Block(UserId),
    /// I unblock this member.
    Unblock(UserId),
    /// I accept or refuse new direct messages.
    Policy(DirectPolicy),
}

impl DirectChoice {
    /// The request that asks it.
    pub(crate) fn request(self) -> DirectRequest {
        match self {
            Self::Block(user_id) => DirectRequest::BlockUser { user_id },
            Self::Unblock(user_id) => DirectRequest::UnblockUser { user_id },
            Self::Policy(policy) => DirectRequest::SetDirectPolicy { policy },
        }
    }
}

/// The composer of a place (F332, F336, F603, F605).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry {
    /// I can write.
    Open,
    /// The server does not let me write in this channel (F605).
    ListedOut,
    /// I only read my private messages on this server (F603).
    NoPrivate,
    /// I blocked the other member of this direct message: « Vous avez
    /// bloqué {pseudo}. » and « Débloquer ».
    Blocked(UserId),
    /// The other member of this direct message is banned, as the server
    /// says: « Vous ne pouvez plus écrire à {pseudo}. ».
    ReadOnly(UserId),
    /// The other member of this direct message refuses direct messages, as
    /// the server says: « {pseudo} n'accepte pas les messages privés. »
    /// (F339).
    Refused(UserId),
}

impl ServerState {
    /// Did I block `user` (F335)?
    pub(crate) fn blocks(&self, user: UserId) -> bool {
        self.controls.blocked.contains(&user)
    }

    /// Do I accept new direct messages (F339)?
    pub(crate) fn direct_policy(&self) -> DirectPolicy {
        self.controls.policy
    }

    /// What the server enables (F340, F366).
    pub(crate) fn features(&self) -> ServerFeatures {
        self.controls.features
    }

    /// The picture of the server (F363): none while the server disables
    /// it (F366).
    pub(crate) fn server_photo(&self) -> Option<&AvatarId> {
        match self.controls.features.server_photo {
            FeatureState::Enabled => self.photo.as_ref(),
            FeatureState::Disabled => None,
        }
    }

    /// Does the server serve conversations of this kind (F340)?
    pub(crate) fn serves(&self, kind: ConversationKind) -> bool {
        serves(self.controls.features, kind)
    }

    /// A choice of mine, acknowledged by the server.
    pub(crate) fn chosen(&mut self, choice: DirectChoice) {
        match choice {
            DirectChoice::Block(user) => {
                self.controls.blocked.insert(user);
            }
            DirectChoice::Unblock(user) => {
                self.controls.blocked.remove(&user);
            }
            DirectChoice::Policy(policy) => self.controls.policy = policy,
        }
    }

    /// The composer of `place`: replaced in a channel where I may not write
    /// (F605), in every conversation if I may not write in private (F603),
    /// then in a direct message whose other member is banned (the server's
    /// state, first), blocked by me, or refuses direct messages (the server's
    /// state, F339).
    pub(crate) fn entry(&self, place: ChannelId) -> Entry {
        let conversation = match self.place(place) {
            Some(PlaceInfo::Conversation(conversation)) => conversation,
            Some(PlaceInfo::Channel(_)) if !self.may_in(place, ChannelAction::Write) => {
                return Entry::ListedOut;
            }
            Some(PlaceInfo::Channel(_)) | None => return Entry::Open,
        };
        if !self.may(ServerRight::SeeMembers) {
            return Entry::NoPrivate;
        }
        if conversation.kind() != ConversationKind::Direct {
            return Entry::Open;
        }
        let Some(other) = conversation.others(self.me).next() else {
            return Entry::Open;
        };
        match conversation.state() {
            ConversationState::ReadOnly => Entry::ReadOnly(other.user_id),
            ConversationState::Open | ConversationState::Refused | ConversationState::Unknown
                if self.blocks(other.user_id) =>
            {
                Entry::Blocked(other.user_id)
            }
            ConversationState::Refused => Entry::Refused(other.user_id),
            ConversationState::Open | ConversationState::Unknown => Entry::Open,
        }
    }

    /// Does a message received live count for me: unread, sound,
    /// notice? Not that of a member I blocked in a conversation (F337);
    /// in a channel nothing changes (F338). Nor, anywhere, the note of a
    /// playback (F540).
    pub(crate) fn counts(&self, message: &ChatMessage) -> bool {
        match message.content {
            MessageContent::Text(_) => {
                self.channel(message.channel_id).is_some() || !self.blocks(message.author_id)
            }
            MessageContent::Playback(_) | MessageContent::Unknown => false,
        }
    }

    /// The server enables or disables its features (F340): the
    /// conversations of a kind it no longer serves leave with their
    /// messages and unread, nothing erased on the server; any change of
    /// the direct messages starts the pages of my list over.
    pub(super) fn features_changed(&mut self, features: ServerFeatures) {
        let before = self.controls.features;
        self.controls.features = features;
        let direct = |features: ServerFeatures| (features.direct_messages, features.groups);
        if direct(before) == direct(features) {
            return;
        }
        let gone = self.conversations.restarted(|kind| serves(features, kind));
        for id in gone {
            self.chats.remove(&id);
        }
    }

    /// The controls kept across a refreshed view, whose snapshot gives
    /// the features.
    pub(super) fn keep_controls(&mut self, kept: DirectControls) {
        let features = self.controls.features;
        self.controls = kept;
        self.features_changed(features);
    }
}

/// Does `features` serve conversations of this kind?
fn serves(features: ServerFeatures, kind: ConversationKind) -> bool {
    let groups = match kind {
        ConversationKind::Direct => FeatureState::Enabled,
        ConversationKind::Group => features.groups,
    };
    features.direct_messages == FeatureState::Enabled && groups == FeatureState::Enabled
}
