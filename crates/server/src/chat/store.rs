//! Chat operations on the storage, to be run in one go on the
//! database thread. The traits are defined here, on the consumer side. What
//! the caller sees is decided by `rights`: a hidden channel or a message
//! predating their arrival does not exist for them (`NotFound`).

use disvoice_protocol::{
    ChannelId, ChatMessage, MessageBody, MessageId, Nickname, Role, Timestamp, UnreadCount, UserId,
};

use super::attachments::{
    AttachmentWriter, MessageChange, MessageFiles, attach_files, check_change, check_files,
};
use super::mentions::{Mentionable, Resolution, resolve};
use super::place::{
    ChannelLookup, ConversationActivity, require_message, require_policy, require_readable,
};
use super::replies::require_target;
use super::rules::advance_read;
use crate::files::{FileReader, LimitRefusal, UploadReader, UsageReader};
use crate::gifs::GifIntake;
use crate::gifs::LibraryRefusal;
use crate::link_preview::store::PreviewLookup;
use crate::provisioning::Atomic;
use crate::rights::direct::{DirectRefusal, Use};
use crate::rights::{
    self, Action, ChannelPolicy, Denied, HistoryFloor, Place, Viewer, authorize, authorize_in,
    authorize_on_message,
};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Reading of messages, with the current nickname of their author. The message
/// quoted by a reply (`ChatMessage.reply`) is returned as it is:
/// `available` if it exists, `unavailable` if it is deleted; what each
/// reader sees of it is chosen afterwards by `rights::message_for`.
pub(crate) trait MessageReader {
    /// Message by identifier.
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError>;
    /// At most `limit` messages of the channel before `before` (all if
    /// `None`) and after `floor` (all if `None`), from newest to
    /// oldest.
    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
    /// At most `limit` messages of the channel after `after` and `floor`
    /// (all if `None`), from oldest to newest (F214).
    fn messages_after(
        &self,
        channel: ChannelId,
        after: MessageId,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
}

/// Message to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MessageDraft {
    /// Channel.
    pub(crate) channel_id: ChannelId,
    /// Author.
    pub(crate) author_id: UserId,
    /// Text; `None` for a message made of files only (F30).
    pub(crate) body: Option<MessageBody>,
    /// Send date.
    pub(crate) created_at: Timestamp,
    /// Message it replies to (F211), verified by `send`.
    pub(crate) reply_to: Option<MessageId>,
}

/// Writing of messages.
pub(crate) trait MessageWriter {
    /// Stores a message; its identifier grows with time.
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError>;
    /// Replaces the text (`None`: files only) and notes the modification
    /// date (F33).
    fn update_message(
        &mut self,
        id: MessageId,
        body: Option<&MessageBody>,
        edited_at: Timestamp,
    ) -> Result<(), StoreError>;
    /// Deletes a message (and its mentions and spans).
    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError>;
    /// Replaces the mentions of a message (F112, F114) and the spans of its
    /// `@nickname` (F281), which keep the identity, never the nickname.
    fn set_mentions(&mut self, id: MessageId, resolution: &Resolution) -> Result<(), StoreError>;
}

/// Known user, candidate for a mention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MentionProfile {
    /// User.
    pub(crate) user_id: UserId,
    /// Their nickname.
    pub(crate) nickname: Nickname,
    /// Their role and history floor, connected or not.
    pub(crate) viewer: Viewer,
}

/// Known users, connected or not, to resolve mentions.
pub(crate) trait MentionDirectory {
    /// All known users.
    fn mention_profiles(&self) -> Result<Vec<MentionProfile>, StoreError>;
}

/// Last message read per user and per channel (F35).
pub(crate) trait ReadStateStore {
    /// Last message read in this channel.
    fn last_read(&self, user: UserId, channel: ChannelId) -> Result<Option<MessageId>, StoreError>;
    /// Stores the last message read.
    fn set_last_read(
        &mut self,
        user: UserId,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<(), StoreError>;
    /// Unread counts of each channel that has any, according to `rules::is_unread`: the
    /// messages under the `floor` never count (F56). Among
    /// them, those that mention `user` by `@nickname`, those that carry
    /// `@tous` (F115, F116, F152), and those that reply to an
    /// existing message of `user` without mentioning them (F215), according to
    /// `replies::notice`.
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError>;
}

/// Refused chat request.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ChatError {
    /// Unknown channel or message, or invisible to the caller.
    #[error("channel or message not found")]
    NotFound,
    /// Rights refusal: message of another (F33, F34), hidden channel (F74).
    #[error(transparent)]
    Forbidden(#[from] Denied),
    /// The message already carries 5 different emojis (F209).
    #[error("the message already carries the maximum number of emojis")]
    ReactionLimitReached,
    /// The channel already carries 50 pinned messages (F217).
    #[error("the channel already carries the maximum number of pinned messages")]
    PinLimitReached,
    /// Upload unknown, of another session or channel, or erased (F233).
    #[error("unknown upload")]
    UnknownUpload,
    /// Upload whose file or thumbnail is not received yet.
    #[error("upload incomplete")]
    UploadIncomplete,
    /// A quota would be exceeded by a GIF of the library (F259).
    #[error("limit reached: {0:?}")]
    Limit(LimitRefusal),
    /// The GIF library is disabled (F252).
    #[error(transparent)]
    Library(LibraryRefusal),
    /// The change would leave a message without text nor file (F238).
    #[error("message without text nor file")]
    InvalidState,
    /// Refused by the conversation: blocked, read only, refused or
    /// disabled (F332, F336, F339, F340).
    #[error("refused by the conversation: {0:?}")]
    Direct(DirectRefusal),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Who makes the request, and when.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Requester {
    /// User.
    pub(crate) user_id: UserId,
    /// Current role and history floor.
    pub(crate) viewer: Viewer,
    /// Instant of the request: a ban is read at it (F332).
    pub(crate) now: Timestamp,
}

/// Mentions of `body`, message `id` of place `channel` set by `policy`,
/// written by `author` of role `role`: only those who can read it are
/// kept (F112, F114, F116), the participants of a conversation only, where
/// nobody mentions everyone (F316); and the spans of its `@nickname` (F281).
fn mentions_of<S: MentionDirectory + ChannelLookup>(
    store: &S,
    (author, role): (UserId, Role),
    body: Option<&MessageBody>,
    (channel, policy): (ChannelId, ChannelPolicy),
    id: MessageId,
) -> Result<Resolution, StoreError> {
    let Some(body) = body.filter(|body| body.as_str().contains('@')) else {
        return Ok(Resolution::none());
    };
    let profiles = store.mention_profiles()?;
    let seats = match policy.place {
        Place::Layout => Vec::new(),
        Place::Conversation(_) => store.seats(channel)?,
    };
    let known: Vec<Mentionable<'_>> = profiles
        .iter()
        .map(|profile| Mentionable {
            user_id: profile.user_id,
            nickname: &profile.nickname,
            can_read: rights::direct::can_read_in(
                policy,
                &seats,
                (profile.user_id, profile.viewer),
                id,
            ),
        })
        .collect();
    let everyone = authorize_in(role, policy, Action::MentionEveryone).is_ok();
    Ok(resolve(body.as_str(), author, everyone, &known))
}

/// A stored message, and the participants of its conversation for whom
/// it made the conversation appear again (F322, F325).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Posted {
    /// Message as stored.
    pub(crate) message: ChatMessage,
    /// Participants whose list shows the conversation again.
    pub(crate) revealed: Vec<UserId>,
}

/// Stores a message (F30, F31), its target if it replies to a message
/// (F211), its files (F233, F250), the GIFs they bring into the library
/// (F249) and its mentions, in one transaction, and returns it as it is
/// stored (quoted message included, to be filtered for each reader). In a
/// conversation, its activity moves and it shows again for every
/// participant (F325).
pub(crate) fn send<S>(
    store: &mut S,
    viewer: Viewer,
    draft: &MessageDraft,
    files: &MessageFiles,
) -> Result<Posted, ChatError>
where
    S: ChannelLookup
        + ConversationActivity
        + MessageReader
        + MessageWriter
        + MentionDirectory
        + AttachmentWriter
        + FileReader
        + UploadReader
        + UsageReader
        + SettingsStore
        + GifIntake
        + Atomic,
{
    let policy = require_post(store, viewer, draft)?;
    let author = (draft.author_id, viewer.role);
    let place = (draft.channel_id, policy);
    store.atomically(|store| {
        let sender = (draft.author_id, viewer);
        let gifs = check_files(store, sender, place, files)?;
        let id = store.insert_message(draft)?;
        attach_files(store, (id, policy), files, &gifs)?;
        let mentions = mentions_of(store, author, draft.body.as_ref(), place, id)?;
        store.set_mentions(id, &mentions)?;
        let revealed = match policy.place {
            Place::Layout => Vec::new(),
            Place::Conversation(_) => {
                let post = (draft.created_at, draft.author_id);
                store.record_message(draft.channel_id, post)?
            }
        };
        let message = require_message(store, id)?;
        Ok(Posted { message, revealed })
    })
}

/// Policy of the place of `draft` once its author, seen as `viewer`, may
/// post there, and the message it replies to is readable.
fn require_post<S: ChannelLookup + MessageReader>(
    store: &S,
    viewer: Viewer,
    draft: &MessageDraft,
) -> Result<ChannelPolicy, ChatError> {
    let requester = Requester {
        user_id: draft.author_id,
        viewer,
        now: draft.created_at,
    };
    let post = Use::Write(viewer.role);
    let policy = require_policy(store, requester, draft.channel_id, post)?;
    authorize(
        viewer.role,
        rights::chat_action(viewer, draft.channel_id, policy),
    )?;
    if let Some(target) = draft.reply_to {
        require_target(store, requester, draft.channel_id, target)?;
    }
    Ok(policy)
}

/// Edits the text of a message of `requester` and removes files from it
/// (F33, F238); its mentions are recomputed in the same transaction. A reply
/// always replies to the same message (F211).
pub(crate) fn edit<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    change: &MessageChange,
    now: Timestamp,
) -> Result<ChatMessage, ChatError>
where
    S: ChannelLookup + MessageReader + MessageWriter + MentionDirectory + AttachmentWriter + Atomic,
{
    let (message, policy) =
        require_readable(store, requester, id, Use::Write(requester.viewer.role))?;
    let caller = (requester.viewer.role, requester.user_id);
    authorize_on_message(caller, policy, message.author_id, Action::EditMessage)?;
    let author = (requester.user_id, requester.viewer.role);
    check_change(&message, change)?;
    let body = change.body.as_ref();
    let place = (message.channel_id, policy);
    store.atomically(|store| {
        store.update_message(id, body, now)?;
        store.detach(id, &change.remove)?;
        let mentions = mentions_of(store, author, body, place, id)?;
        store.set_mentions(id, &mentions)?;
        require_message(store, id)
    })
}

/// Deletes a message: their own, or any for an admin in a channel (F33,
/// F34); one's own only in a conversation (F326). Returns the channel of the
/// message, and whether files or pictures of its preview lost a reference
/// (F389).
pub(crate) fn delete<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<(ChannelId, Holding), ChatError>
where
    S: ChannelLookup + MessageReader + MessageWriter + PreviewLookup,
{
    let (message, policy) = require_readable(store, requester, id, Use::Withdraw)?;
    let caller = (requester.viewer.role, requester.user_id);
    authorize_on_message(caller, policy, message.author_id, Action::DeleteMessage)?;
    let pictures = store.holds_preview_pictures(id)?;
    store.delete_message(id)?;
    let holding = match message.content.attachments().is_empty() && !pictures {
        true => Holding::Nothing,
        false => Holding::Files,
    };
    Ok((message.channel_id, holding))
}

/// Did a change remove references to files? Only then are the contents
/// collected, so that a change of text never waits for the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holding {
    /// No file was concerned.
    Nothing,
    /// Files, or pictures of a link preview, lost a reference.
    Files,
}

/// Marks the channel read up to `message`, which must belong to it and be
/// readable by the caller (F35, F55); returns where the place lives, a
/// conversation publishing the reading (F328).
pub(crate) fn mark_read<S>(
    store: &mut S,
    requester: Requester,
    channel: ChannelId,
    message: MessageId,
) -> Result<Place, ChatError>
where
    S: ChannelLookup + MessageReader + ReadStateStore,
{
    let policy = require_policy(store, requester, channel, Use::Read)?;
    let viewer = requester.viewer;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    let (found, _) = require_readable(store, requester, message, Use::Read)?;
    if found.channel_id != channel {
        return Err(ChatError::NotFound);
    }
    let user = requester.user_id;
    if let Some(read) = advance_read(store.last_read(user, channel)?, message) {
        store.set_last_read(user, channel, read)?;
    }
    Ok(policy.place)
}

#[cfg(test)]
mod tests;
