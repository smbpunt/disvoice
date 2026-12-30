//! Rights check: the only place that decides whether a role can perform an
//! action (role table of the spec), including on messages depending on
//! whether they are the caller's or another's, who sees a channel reserved to
//! admins (F73, F74), which message a user can read according to the channel
//! history (F54, F55), who moderates voice (F108 to F111), who sends a video,
//! stops it and learns who watches it (F119, F124, F460, F477, `video`), who
//! can mention everyone (F114), what an invited
//! member sees (F110), what a reader sees of a quoted message (F213), what a
//! requester can search (F223, `search`), files (F232, F236, `files`), the
//! storage and its quotas (F255 to F260, `storage`), the GIF library (F249,
//! F251, `gifs`), the profiles (F278, F283, F293 to F296, F312, `profile`),
//! the conversations (F315, F316, F322, F326, F330, `direct`), the picture
//! of the server (F361, F362, F366, `server_photo`), its theme (F506, F507,
//! `server_theme`), the link previews (F395, F398, F428, `previews`), the music
//! and videos (F522, F541, F542, `playback`), the lists of members (`members`).

pub(crate) mod direct;
mod files;
mod floor;
mod gifs;
mod layout;
pub(crate) mod members;
pub(crate) mod playback;
mod previews;
mod profile;
mod search;
mod server_photo;
mod server_theme;
mod storage;
mod video;
mod voice;

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ChatMessage, ErrorCode, FilePolicy, HistoryMode,
    MessageId, Reply, Role, SharePolicy, UserId,
};

pub(crate) use files::{SessionKey, authorize_files, can_read_file, can_use_upload};
pub(crate) use floor::HistoryFloor;
pub(crate) use gifs::{authorize_gif_library, feeds_gif_library};
pub(crate) use layout::{visible_channels, visible_layout};
pub(crate) use previews::{
    authorize_preview_removal, authorize_preview_settings, can_read_preview, sees_preview_settings,
};
pub(crate) use profile::{
    PartDisabled, ProfileRefusal, authorize_avatar_removal, authorize_profile_change,
    authorize_profile_moderation, can_read_avatars, parts_for, require_part,
};
pub(crate) use search::{Searchable, search_in_channel, search_on_server};
pub(crate) use server_photo::{
    ServerPhotoDisabled, authorize_server_photo, require_server_photo, shown_server_photo,
};
pub(crate) use server_theme::authorize_server_theme;
pub(crate) use storage::{bound_by_member_quota, sees_storage, storage_alert_for};
pub(crate) use video::{authorize_video, can_see_watchers, video_policy};
pub(crate) use voice::{authorize_priority, authorize_voice_moderation, can_see_voice, guest_seat};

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
    /// Current role.
    pub(crate) role: Role,
    /// History floor.
    pub(crate) history_floor: HistoryFloor,
    /// Reserved channel where an admin moved them (F110): they see its voice,
    /// not its chat, as long as they are there.
    pub(crate) guest: Option<ChannelId>,
}

impl Viewer {
    /// User without an invitation.
    pub(crate) fn new(role: Role, history_floor: HistoryFloor) -> Self {
        Self {
            role,
            history_floor,
            guest: None,
        }
    }
}

/// Settings of a place of chat that decide what each person sees of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChannelPolicy {
    /// Everyone, or reserved to admins.
    pub(crate) audience: ChannelAudience,
    /// Full history or since arrival.
    pub(crate) history: HistoryMode,
    /// Channel of the layout, or conversation as one of its participants
    /// reaches it.
    pub(crate) place: Place,
}

impl ChannelPolicy {
    /// Policy of a channel of the layout.
    pub(crate) fn of(channel: &ChannelInfo) -> Self {
        Self {
            audience: channel.audience,
            history: channel.history,
            place: Place::Layout,
        }
    }
}

/// Where a place of chat lives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Place {
    /// Channel of the layout: the role and the history of the channel decide.
    #[default]
    Layout,
    /// Conversation, as a participant whose floor is this one reaches it
    /// (F320, F330): nothing at or under the floor is readable, and the
    /// role gives nothing (`direct`).
    Conversation(HistoryFloor),
}

/// Action subject to authorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Join this voice channel and speak there.
    UseVoice(ChannelPolicy),
    /// Read the history of this channel and write to it.
    Chat(ChannelPolicy),
    /// Create, rename, move, delete channels and categories, set
    /// their bitrate, their history, their access, their right to share and
    /// their formatting (F199).
    ManageChannels,
    /// Kick, ban or unban an identity (F41, F90).
    Moderate,
    /// Promote or demote an admin.
    ManageRoles,
    /// Change the name, the password, the picture of the server or its
    /// attenuation of the priority speaker (F438).
    ManageServer,
    /// Read, plan and apply the complete configuration of the server
    /// (F87 to F89).
    ManageConfig,
    /// Edit a message (F33).
    EditMessage(Ownership),
    /// Delete a message (F33, F34).
    DeleteMessage(Ownership),
    /// Write or read the chat of the reserved channel where one is only invited to
    /// voice (F110): refused to everyone.
    GuestChat,
    /// Mute, move or remove from voice this user (F108,
    /// F110, F111). Nobody moderates themselves: a muted target does not
    /// lift their mute.
    ModerateVoice(Ownership),
    /// Send a share or a webcam in a channel set up that way (F119, F469).
    SendVideo(SharePolicy),
    /// Lower the others while speaking in one's voice channel (F429).
    SpeakWithPriority,
    /// Stop that share or that webcam (F124, F477).
    StopVideo(Ownership),
    /// Mention all readers of a channel with `@tous` (F114).
    MentionEveryone,
    /// Remove an emoji from a message, for everyone who added it (F210).
    ClearReaction,
    /// Pin or unpin a message (F217).
    Pin,
    /// Send files in a channel set up that way (F236).
    SendFiles(FilePolicy),
    /// See the storage, set the quotas and clean up (F255 to F259).
    ManageStorage,
    /// Import, rename, remove GIFs of the library; enable it (F251, F252).
    ManageGifs,
    /// Change a profile: one's own, or the nickname of another (F278, F283).
    EditProfile(Ownership),
    /// Remove the tagline or a link of a member, oneself included, or the
    /// picture of another (F296, F302).
    ModerateProfile,
    /// Remove the link preview of a message one reads (F394, F395).
    RemovePreview(Ownership),
    /// Read and change the settings of the link previews (F398, F399).
    ManagePreviews,
}

/// Action refused for this role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("action {action:?} forbidden for role {role:?}")]
pub(crate) struct Denied {
    /// Role of the user.
    pub(crate) role: Role,
    /// Action refused.
    pub(crate) action: Action,
}

impl From<Denied> for ErrorCode {
    /// An invisible channel does not exist for the caller: `not_found`, not
    /// `forbidden` (F74).
    fn from(denied: Denied) -> Self {
        match denied.action {
            Action::UseVoice(_) | Action::Chat(_) => ErrorCode::NotFound,
            Action::ManageChannels
            | Action::Moderate
            | Action::ManageRoles
            | Action::ManageServer
            | Action::ManageConfig
            | Action::EditMessage(_)
            | Action::DeleteMessage(_)
            | Action::GuestChat
            | Action::ModerateVoice(_)
            | Action::SendVideo(_)
            | Action::SpeakWithPriority
            | Action::StopVideo(_)
            | Action::MentionEveryone
            | Action::ClearReaction
            | Action::Pin
            | Action::ManageStorage
            | Action::ManageGifs
            | Action::EditProfile(_)
            | Action::ModerateProfile
            | Action::RemovePreview(_)
            | Action::ManagePreviews => ErrorCode::Forbidden,
            Action::SendFiles(_) => ErrorCode::FilesNotAllowed,
        }
    }
}

/// Does a user of this role see a channel of this audience (F74)?
pub(crate) fn can_see_channel(role: Role, audience: ChannelAudience) -> bool {
    match audience {
        ChannelAudience::Everyone => true,
        ChannelAudience::Admins => role == Role::Admin,
    }
}

/// Can `viewer` read this message of a channel set by `policy`? In
/// "since arrival", a message predating their arrival never reaches them
/// (F54, F55); the voice guest of a reserved channel reads none of them
/// (F110). A request targeting an unreadable message by its identifier
/// (react, pin, edit…) answers `not_found`, guests included, as
/// for an unknown identifier: otherwise the difference with `forbidden`
/// would reveal which identifiers exist.
pub(crate) fn can_read_message(viewer: Viewer, policy: ChannelPolicy, message: MessageId) -> bool {
    if !can_read_chat(viewer, policy) {
        return false;
    }
    readable_floor(viewer, policy).is_none_or(|floor| floor.admits(message))
}

/// Message quoted by a reply as `viewer` sees it (F212, F213): the
/// reply is in the same channel as the quoted message, set by `policy`.
/// Its text and author go only to a reader who can read it;
/// otherwise (predating their arrival, F55), it is `unavailable`, like a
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

/// First readable message of a channel: the oldest ones are hidden by
/// the floor in "since arrival" (F54). `None`: everything is readable.
pub(crate) fn readable_floor(viewer: Viewer, policy: ChannelPolicy) -> Option<HistoryFloor> {
    match (policy.place, policy.history) {
        (Place::Conversation(floor), _) => Some(floor),
        (Place::Layout, HistoryMode::Full) => None,
        (Place::Layout, HistoryMode::SinceJoin) => Some(viewer.history_floor),
    }
}

/// Does `viewer` read the chat (and the unread counts) of this channel? A voice guest of
/// a reserved channel does not read its chat (F110).
pub(crate) fn can_read_chat(viewer: Viewer, policy: ChannelPolicy) -> bool {
    can_see_channel(viewer.role, policy.audience)
}

/// Chat action of `viewer` in this channel: that of a voice guest
/// (refused with `forbidden`) or that of everyone. Only used for
/// requests that name the channel, which the guest already knows; those that
/// target a message go through `can_read_message`.
pub(crate) fn chat_action(viewer: Viewer, channel: ChannelId, policy: ChannelPolicy) -> Action {
    if viewer.guest == Some(channel) && !can_read_chat(viewer, policy) {
        Action::GuestChat
    } else {
        Action::Chat(policy)
    }
}

/// Can role `role` perform `action`?
pub(crate) fn is_allowed(role: Role, action: Action) -> bool {
    match action {
        Action::UseVoice(policy) | Action::Chat(policy) => can_see_channel(role, policy.audience),
        Action::EditMessage(Ownership::Own)
        | Action::DeleteMessage(Ownership::Own)
        | Action::EditProfile(Ownership::Own)
        | Action::RemovePreview(Ownership::Own) => true,
        // Nobody edits another's message, not even an admin.
        Action::EditMessage(Ownership::Others) => false,
        Action::GuestChat | Action::ModerateVoice(Ownership::Own) => false,
        Action::SendVideo(policy) => match policy {
            SharePolicy::Everyone => true,
            SharePolicy::Admins => role == Role::Admin,
            SharePolicy::Nobody => false,
        },
        Action::SendFiles(policy) => match policy {
            FilePolicy::Everyone => true,
            FilePolicy::Admins => role == Role::Admin,
            FilePolicy::Nobody => false,
        },
        Action::StopVideo(Ownership::Own) => true,
        Action::ManageChannels
        | Action::Moderate
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::DeleteMessage(Ownership::Others)
        | Action::ModerateVoice(Ownership::Others)
        | Action::SpeakWithPriority
        | Action::StopVideo(Ownership::Others)
        | Action::MentionEveryone
        | Action::ClearReaction
        | Action::Pin
        | Action::ManageStorage
        | Action::ManageGifs
        | Action::EditProfile(Ownership::Others)
        | Action::ModerateProfile
        | Action::RemovePreview(Ownership::Others)
        | Action::ManagePreviews => role == Role::Admin,
    }
}

/// Authorizes the action or returns the refusal.
pub(crate) fn authorize(role: Role, action: Action) -> Result<(), Denied> {
    if is_allowed(role, action) {
        Ok(())
    } else {
        Err(Denied { role, action })
    }
}

/// Authorizes an action of the chat in a place set by `policy`: the role
/// decides in a channel of the layout; in a conversation it gives nothing,
/// `direct::is_allowed` decides (F316, F326).
pub(crate) fn authorize_in(
    role: Role,
    policy: ChannelPolicy,
    action: Action,
) -> Result<(), Denied> {
    let allowed = match policy.place {
        Place::Layout => is_allowed(role, action),
        Place::Conversation(_) => direct::is_allowed(action),
    };
    if allowed {
        Ok(())
    } else {
        Err(Denied { role, action })
    }
}

/// Authorizes an action on a message written by `author`, in a place set
/// by `policy`.
pub(crate) fn authorize_on_message(
    (role, caller): (Role, UserId),
    policy: ChannelPolicy,
    author: UserId,
    action: fn(Ownership) -> Action,
) -> Result<(), Denied> {
    authorize_in(role, policy, action(Ownership::of(caller, author)))
}

#[cfg(test)]
mod tests;
