//! Rights check: the only place that decides whether someone may do something,
//! and why. Their roles give them rights (F592 to F598, `roles`), read as
//! [`Powers`], and the lists of the channels say what they do there (F604,
//! F611, `channels`); what they do against someone goes through one function
//! (F594, F598, F600, `gestures`). It also decides which message a user can
//! read according to the channel history (F54, F55), who moderates voice (F108
//! to F111), who sends a video, stops it and learns who watches it (F119, F124,
//! F460, F477, `video`), what an invited member sees (F110), what a reader sees
//! of a quoted message (F213), what a requester can search (F223, `search`),
//! files (F232, F236, `files`), the storage and its quotas (F255 to F260,
//! `storage`), the GIF library (F249, F251, `gifs`), the profiles (F278, F283,
//! F293 to F296, F312, `profile`), the conversations (F315, F316, F322, F326,
//! F330, `direct`), the picture of the server (F361, F362, F366,
//! `server_photo`), its theme (F506, F507, `server_theme`), the link previews
//! (F395, F398, F428, `previews`), the music and videos (F522, F541, F542,
//! `playback`), the lists of members (`members`), who sees a channel before and
//! after a change (F596, F609, `sight`), since when they read it (F608,
//! `access`), and what « See as » says (F610, `explain`).

mod access;
mod channels;
mod denied;
pub(crate) mod direct;
mod explain;
mod files;
mod floor;
mod gestures;
mod gifs;
mod layout;
pub(crate) mod members;
pub(crate) mod playback;
mod powers;
mod previews;
mod profile;
mod roles;
mod search;
mod server_photo;
mod server_theme;
mod sight;
mod storage;
mod table;
mod video;
mod voice;

use disvoice_protocol::{
    ChannelAction, ChannelId, ChatMessage, HistoryMode, MessageId, Reply, ServerRight, UserId,
};

pub(crate) use access::Accesses;
#[cfg(test)]
pub(crate) use channels::fixtures as channel_fixtures;
pub(crate) use channels::{ChannelPolicy, ChannelRules, Channels, Listed, Place};
pub(crate) use denied::Denied;
pub(crate) use explain::{NotExplained, explain};
pub(crate) use files::{SessionKey, authorize_files, can_read_file, can_use_upload};
pub(crate) use floor::HistoryFloor;
pub(crate) use gestures::{Gesture, Seated};
pub(crate) use gifs::{
    authorize_gif_browsing, authorize_gif_library, authorize_gifs, feeds_gif_library,
};
pub(crate) use layout::{VisibleLayout, seen_layout, visible_layout};
pub(crate) use powers::{Decision, Powers, Why, WhyNot};
pub(crate) use previews::{authorize_preview_settings, can_read_preview, sees_preview_settings};
pub(crate) use profile::{
    PartDisabled, ProfileRefusal, authorize_avatar_removal, can_read_avatars, parts_for,
    require_part,
};
#[cfg(test)]
pub(crate) use roles::fixtures;
pub(crate) use roles::{OwnRights, Role, Roles, descends_from};
pub(crate) use search::{Searchable, search_in_channel, search_on_server};
pub(crate) use server_photo::{
    ServerPhotoDisabled, authorize_server_photo, require_server_photo, shown_server_photo,
};
pub(crate) use server_theme::authorize_server_theme;
pub(crate) use sight::{Sight, closed, opened};
pub(crate) use storage::{bound_by_member_quota, sees_storage, storage_alert_for};
#[cfg(test)]
pub(crate) use table::tests::{table_of, table_since};
pub(crate) use table::{RightsRevision, RightsTable, StoredRights};
pub(crate) use video::can_see_watchers;
pub(crate) use voice::can_see_voice;

/// Who owns the targeted message, from the caller's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// Message of the caller.
    Own,
    /// Message of another user.
    Others,
}

impl Ownership {
    /// Ownership of a message written by `author`, as seen by `caller`.
    pub(crate) fn of(caller: UserId, author: UserId) -> Self {
        if caller == author {
            Ownership::Own
        } else {
            Ownership::Others
        }
    }
}

/// What must be known about a user to decide what they see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Viewer {
    /// What they may do on the server.
    pub(crate) powers: Powers,
    /// Channel that they do not see and where someone moved them (F110): they see
    /// its voice, not its chat, as long as they are there.
    pub(crate) guest: Option<ChannelId>,
}

impl Viewer {
    /// User without an invitation.
    pub(crate) fn new(powers: Powers) -> Self {
        Self {
            powers,
            guest: None,
        }
    }
}

/// Action subject to authorization. What is done against someone is a
/// [`Gesture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Do this in a channel, for the roles of its list (F604); built by
    /// [`ChannelPolicy::action`]. Seeing it is reading it, joining its voice
    /// and, until the lists of the chat are applied, writing and reacting.
    In(ChannelAction, Listed),
    /// Create, rename, move, delete channels and categories.
    ManageChannels,
    /// Read and change the settings of the channels (F604, F611).
    SetChannels,
    /// List the members that are not connected (F584).
    ListMembers,
    /// List the bans and lift one (F90, F584).
    ManageBans,
    /// Create, change, order and delete the roles (F592 to F596).
    ManageRoles,
    /// Change the name, the password, the picture of the server or its
    /// attenuation of the priority speaker (F438), switch the GIF library on
    /// or off (F252).
    ManageServer,
    /// Read, plan and apply the complete configuration of the server
    /// (F87 to F89).
    ManageConfig,
    /// Edit a message (F33).
    EditMessage(Ownership),
    /// Write or read the chat of the channel where one is only invited to voice
    /// (F110): refused to everyone.
    GuestChat,
    /// See the queue of a voice channel and who watches a share from outside,
    /// stop its music, clear its queue (F600).
    ModerateVoice,
    /// Control the music and the videos asked for by others, and their order, in
    /// a channel where one is not (F522, F562, F606).
    ControlPlayback,
    /// Lower the others while speaking in one's voice channel (F429).
    SpeakWithPriority,
    /// Remove an emoji from a message, for everyone who added it (F210).
    ClearReaction,
    /// Pin or unpin a message (F217).
    Pin,
    /// See the storage, set the quotas and clean up (F255 to F259).
    ManageStorage,
    /// Import, rename, remove GIFs of the library (F251).
    ManageGifs,
    /// Read and change the settings of the link previews (F398, F399).
    ManagePreviews,
}

/// Does someone with these powers see a channel set by `policy` (F74, F604)?
pub(crate) fn can_see_channel(powers: Powers, policy: &ChannelPolicy) -> bool {
    decide(powers, policy.action(ChannelAction::View)).is_allowed()
}

/// Can `viewer` read this message of a channel set by `policy`, as they reach
/// it ([`ChannelPolicy::reached`])? In "since arrival", a message predating
/// their access never reaches them (F54, F55, F608); the voice guest of a
/// channel reads none of them (F110). A request targeting an unreadable
/// message by its identifier (react, pin, edit…) answers `not_found`, guests
/// included, as for an unknown identifier: otherwise the difference with
/// `forbidden` would reveal which identifiers exist.
pub(crate) fn can_read_message(viewer: Viewer, policy: ChannelPolicy, message: MessageId) -> bool {
    if !can_read_chat(viewer, policy) {
        return false;
    }
    readable_floor(policy).is_some_and(|floor| floor.admits(message))
}

/// Message quoted by a reply as `viewer` sees it (F212, F213): the
/// reply is in the same channel as the quoted message, set by `policy`.
/// Its text and author go only to a reader who can read it;
/// otherwise (predating their access, F55), it is `unavailable`, like a
/// deleted message.
pub(crate) fn quote_for(viewer: Viewer, policy: ChannelPolicy, quote: Reply) -> Reply {
    match quote {
        Reply::Available { message_id, .. } if !can_read_message(viewer, policy, message_id) => {
            Reply::Unavailable
        }
        Reply::Available { .. } | Reply::Unavailable => quote,
    }
}

/// `message`, readable by `viewer`, with the quoted-message variant chosen
/// for them (`quote_for`). Every `ChatMessage` sent to a reader goes through
/// here.
pub(crate) fn message_for(
    viewer: Viewer,
    policy: ChannelPolicy,
    message: ChatMessage,
) -> ChatMessage {
    ChatMessage {
        reply: message.reply.map(|quote| quote_for(viewer, policy, quote)),
        ..message
    }
}

/// What is readable of a place by whoever reaches it as `policy` says: nothing
/// for `None`, otherwise all that this floor admits. In "since arrival", it is
/// that of their access (F54, F608). The only place that decides it.
pub(crate) fn readable_floor(policy: ChannelPolicy) -> Option<HistoryFloor> {
    match (policy.place, policy.history) {
        (Place::Conversation(floor), _) => Some(floor),
        (Place::Layout, HistoryMode::Full) => policy.access.map(|_| HistoryFloor::BEGINNING),
        (Place::Layout, HistoryMode::SinceJoin) => policy.access,
    }
}

/// Does `viewer` read the chat (and the unread counts) of this channel? A voice
/// guest does not (F110).
pub(crate) fn can_read_chat(viewer: Viewer, policy: ChannelPolicy) -> bool {
    match policy.place {
        Place::Layout => can_see_channel(viewer.powers, &policy),
        // Whoever has a policy of it takes part in it: no role counts.
        Place::Conversation(_) => true,
    }
}

/// Chat action of `viewer` in this channel: that of a voice guest
/// (refused with `forbidden`) or that of everyone. Only used for
/// requests that name the channel, which the guest already knows; those that
/// target a message go through `can_read_message`.
fn chat_action(viewer: Viewer, channel: ChannelId, policy: ChannelPolicy) -> Action {
    if viewer.guest == Some(channel) && !can_read_chat(viewer, policy) {
        Action::GuestChat
    } else {
        policy.action(ChannelAction::View)
    }
}

/// Authorizes `viewer` to use the chat of this channel, or of a conversation
/// that they take part in.
pub(crate) fn authorize_chat(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
) -> Result<(), Denied> {
    let action = chat_action(viewer, channel, policy);
    authorize_in(viewer.powers, policy, action)
}

/// May someone with these powers perform `action`, and why?
pub(crate) fn decide(powers: Powers, action: Action) -> Decision {
    match action {
        Action::In(action, list) => powers.listed(action, list),
        Action::EditMessage(Ownership::Own) => Decision::Allowed(Why::Own),
        // Nobody edits another's message, not even an admin.
        Action::EditMessage(Ownership::Others) => Decision::Denied(WhyNot::NotOwn),
        Action::GuestChat => Decision::Denied(WhyNot::Guest),
        Action::ManageChannels => powers.server(ServerRight::ManageChannels),
        Action::ClearReaction | Action::Pin => powers.server(ServerRight::ModerateMessages),
        Action::ModerateVoice | Action::SpeakWithPriority => {
            powers.server(ServerRight::ModerateVoice)
        }
        Action::ManageBans => powers.server(ServerRight::ManageMembers),
        Action::ListMembers => powers.either(ServerRight::ManageMembers, ServerRight::GiveRoles),
        Action::ManageGifs => powers.server(ServerRight::ManageGifs),
        Action::SetChannels
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::ControlPlayback
        | Action::ManageStorage
        | Action::ManagePreviews => powers.admins_only(),
    }
}

/// Authorizes the action or returns the refusal.
pub(crate) fn authorize(powers: Powers, action: Action) -> Result<(), Denied> {
    let refused = |why| Denied::action(action, why);
    decide(powers, action).or_refuse(refused).map(|_| ())
}

/// Does someone with these powers read the settings of the channels, and learn
/// that they changed (F611)?
pub(crate) fn sees_settings(powers: Powers) -> bool {
    decide(powers, Action::SetChannels).is_allowed()
}

/// Authorizes an action of the chat in a place set by `policy`: the roles
/// decide in a channel of the layout; in a conversation they give nothing,
/// `direct::decide` does (F316, F326).
pub(crate) fn authorize_in(
    powers: Powers,
    policy: ChannelPolicy,
    action: Action,
) -> Result<(), Denied> {
    match policy.place {
        Place::Layout => authorize(powers, action),
        Place::Conversation(_) => {
            let refused = |why| Denied::action(action, why);
            direct::decide(action).or_refuse(refused).map(|_| ())
        }
    }
}

/// Authorizes `by` to delete a message, or to remove its link preview, in a
/// place set by `policy` where they read it: one's own always, that of another
/// by moderating it, never in a conversation, admins included (F326, F395,
/// F600).
pub(crate) fn authorize_on_message(
    roles: &Roles,
    (by, author): (UserId, UserId),
    policy: ChannelPolicy,
    gesture: Gesture,
) -> Result<(), Denied> {
    match policy.place {
        Place::Conversation(_) if by != author => Err(Denied::gesture(gesture, WhyNot::NotOwn)),
        Place::Layout | Place::Conversation(_) => roles.act_on(by, author, gesture).map(|_| ()),
    }
}

#[cfg(test)]
mod tests;
