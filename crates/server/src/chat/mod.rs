//! Chat of the channels and of the conversations (F30–F35, F53–F56, F316):
//! sending, editing, deleting, history, unread counts, mentions (F112,
//! F114–F116, F198), replies (F211 to F215), reactions (F206 to F210,
//! `reactions`), pinned messages (F217 to F219, `pins`) and search (F220 to
//! F224, `search`). Events are broadcast, author included, only to the
//! sessions that can read the message (`audience`), each with the variant of
//! the quoted message chosen for it.

mod attachments;
mod audience;
mod history;
pub(crate) mod launch;
mod mentions;
mod page;
pub(crate) mod pins;
pub(crate) mod place;
pub(crate) mod previews;
pub(crate) mod reactions;
mod replies;
mod rules;
pub(crate) mod search;
mod store;

use disvoice_protocol::{
    ChannelId, ChatMessage, ErrorCode, FileIds, History, HistoryAnchor, MessageBody,
    MessageContent, MessageId, OutgoingContent, ServerMessage, UnreadCount, UserId,
};

pub(crate) use attachments::{
    AttachmentWriter, Contents, MessageChange, MessageFiles, StoredGif, Uploads, searchable_text,
};
pub(crate) use mentions::{Mentionable, Resolution, SpanPlace, resolve};
pub(crate) use page::{Keep, fit, message_bytes};
pub(crate) use pins::{PinReader, PinWriter};
pub(crate) use place::{ChannelLookup, ChatPlace, ConversationActivity, admit_use, policy_for};
pub(crate) use reactions::{Reaction, ReactionReader, ReactionWriter};
#[cfg(test)]
pub(crate) use replies::{Notice, notice};
#[cfg(test)]
pub(crate) use rules::is_unread;
pub(crate) use rules::page as split_page;
pub(crate) use search::SearchReader;
pub(crate) use store::{
    MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter, ReadStateStore,
};

use crate::hub::{ChatEvent, OnlineSession};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{HistoryFloor, Place, Viewer};
use crate::storage::SqliteStore;
pub(crate) use audience::{About, broadcast, broadcast_chat};
use store::{ChatError, Requester};

impl From<ChatError> for ErrorCode {
    fn from(error: ChatError) -> Self {
        match error {
            ChatError::NotFound => ErrorCode::NotFound,
            ChatError::Forbidden(denied) => denied.into(),
            ChatError::ReactionLimitReached => ErrorCode::ReactionLimitReached,
            ChatError::PinLimitReached => ErrorCode::PinLimitReached,
            ChatError::UnknownUpload => ErrorCode::UnknownUpload,
            ChatError::UploadIncomplete => ErrorCode::UploadIncomplete,
            ChatError::Limit(refusal) => refusal.into(),
            ChatError::Library(refusal) => refusal.into(),
            ChatError::InvalidState => ErrorCode::InvalidState,
            ChatError::Direct(refusal) => refusal.into(),
            ChatError::Store(error) => internal(error),
        }
    }
}

/// Runs a chat operation on the database thread.
async fn run<R, F>(context: &Context, job: F) -> Result<R, ErrorCode>
where
    R: Send + 'static,
    F: FnOnce(&mut SqliteStore) -> Result<R, ChatError> + Send + 'static,
{
    context
        .database
        .call(job)
        .await
        .map_err(internal)?
        .map_err(ErrorCode::from)
}

/// Broadcasts the event `event` of message `id` to those who can
/// read it, if the request changed something: `changed` then carries the
/// channel of the message; `None` (request without effect), nothing is broadcast.
async fn broadcast_if_changed(
    context: &Context,
    changed: Option<ChannelId>,
    id: MessageId,
    event: impl FnOnce(ChannelId) -> ServerMessage,
) -> Result<(), ErrorCode> {
    match changed {
        Some(channel) => broadcast(context, channel, About::Message(id), event(channel)).await,
        None => Ok(()),
    }
}

/// Sends a response to the caller alone (`history`, `reactors`, `pins`).
async fn send_to_caller(
    context: &Context,
    caller: Caller,
    message: ServerMessage,
) -> Result<(), ErrorCode> {
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}

fn requester(context: &Context, caller: Caller) -> Requester {
    Requester {
        user_id: caller.user_id,
        viewer: caller.viewer(),
        now: context.clock.now(),
    }
}

/// What the caller sees according to the registry: current role (a demoted
/// admin no longer writes `@tous`) and invitation in a reserved channel
/// (F110), whose chat is refused to them (`forbidden`) rather than nonexistent.
pub(crate) async fn viewer_of(context: &Context, caller: Caller) -> Result<Viewer, ErrorCode> {
    let session = context
        .hub
        .session_of(caller.user_id)
        .await
        .map_err(internal)?;
    Ok(current_viewer(caller.viewer(), session.as_ref()))
}

/// The caller, with what the registry knows about them (`viewer_of`): current
/// role and invitation in a reserved channel.
async fn current_requester(context: &Context, caller: Caller) -> Result<Requester, ErrorCode> {
    Ok(Requester {
        viewer: viewer_of(context, caller).await?,
        ..requester(context, caller)
    })
}

/// What the session sees according to the registry, more recent than what the
/// session knows about itself; outside the registry (session closing), what
/// it knows.
fn current_viewer(known: Viewer, session: Option<&OnlineSession>) -> Viewer {
    session.map_or(known, OnlineSession::viewer)
}

/// `send_message`: stores with its target, its files and its mentions then
/// broadcasts `message_created` (F30, F31, F35, F112, F211, F233).
pub(crate) async fn send(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    content: OutgoingContent,
    reply_to: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let uploads = content.attachments().as_slice().to_vec();
    let files = if uploads.is_empty() {
        MessageFiles::Nothing
    } else {
        MessageFiles::Uploads(Uploads {
            session: caller.session(),
            ids: uploads,
            now: context.clock.now(),
        })
    };
    let body = content.body().cloned();
    post(context, caller, (channel_id, body, reply_to), files).await
}

/// `send_gif`: a message without text whose file is this GIF of the library,
/// stored then broadcast like any `message_created` (F250).
pub(crate) async fn send_gif(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    gif: StoredGif,
    reply_to: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let message = (channel_id, None, reply_to);
    post(context, caller, message, MessageFiles::Gif(gif)).await
}

/// Stores a message of `caller` in a channel, with its text, its target and
/// its files, then broadcasts it.
async fn post(
    context: &Context,
    caller: Caller,
    (channel_id, body, reply_to): (ChannelId, Option<MessageBody>, Option<MessageId>),
    files: MessageFiles,
) -> Result<(), ErrorCode> {
    let draft = MessageDraft {
        channel_id,
        author_id: caller.user_id,
        body,
        created_at: context.clock.now(),
        reply_to,
    };
    let viewer = viewer_of(context, caller).await?;
    let posted = run(context, move |db| store::send(db, viewer, &draft, &files)).await?;
    // The conversation appears before the message that makes it appear
    // (F322, F325).
    // The message is stored: a failed announce costs the message neither to
    // its author nor to the others.
    for user in posted.revealed {
        if let Err(error) = crate::direct::announce_opened(context, user, channel_id).await {
            tracing::warn!("conversation not announced to user {user}: {error:?}");
        }
    }
    let (id, may_link) = (posted.message.id, may_have_link(&posted.message));
    broadcast_chat(context, ChatEvent::Created, posted.message).await?;
    // The message is out: its preview, if any, comes after it (F391).
    if may_link {
        context.previews.request(id, caller.user_id);
    }
    Ok(())
}

/// May the text of `message` hold a link (F382)? A quick look, so that a
/// message without one asks no preview; the link itself is decided later.
fn may_have_link(message: &ChatMessage) -> bool {
    match &message.content {
        MessageContent::Text(content) => content.body_text().to_ascii_lowercase().contains("http"),
        // The link of a note is not in a text: no preview (F539).
        MessageContent::Playback(_) => false,
    }
}

/// `edit_message`: edits their message, removes the files asked, recomputes
/// its mentions, erases the removed files from the disk, then broadcasts
/// `message_edited` (F33, F112, F238); its link preview follows its first
/// link (F397).
pub(crate) async fn edit(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    body: Option<MessageBody>,
    remove: FileIds,
) -> Result<(), ErrorCode> {
    let requester = requester(context, caller);
    let now = requester.now;
    let change = MessageChange {
        body,
        remove: remove.as_slice().to_vec(),
    };
    let removes_files = !change.remove.is_empty();
    let edited = run(context, move |db| {
        store::edit(db, requester, message_id, &change, now)
    })
    .await?;
    if removes_files || edited.preview.pictures {
        crate::files::collect(context).await;
    }
    let place = (edited.message.channel_id, message_id);
    broadcast_chat(context, ChatEvent::Edited, edited.message).await?;
    previews::follow_edit(context, place, caller.user_id, edited.preview).await
}

/// `delete_message`: deletes, erases its files from the disk, then
/// broadcasts `message_deleted` (F33, F34).
pub(crate) async fn delete(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = requester(context, caller);
    let deleted = run(context, move |db| store::delete(db, requester, message_id)).await?;
    let (channel_id, holding) = deleted;
    match holding {
        store::Holding::Files => crate::files::collect(context).await,
        store::Holding::Nothing => {}
    }
    let message = ServerMessage::MessageDeleted {
        channel_id,
        message_id,
    };
    broadcast(context, channel_id, About::Message(message_id), message).await
}

/// `fetch_history`: sends the page (`history`) around the anchor to the
/// requester alone, with the reactions of their messages as seen by them and
/// the pinned messages of the place they can read (F32, F206, F214, F218).
pub(crate) async fn history(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    anchor: HistoryAnchor,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let found = run(context, move |db| {
        history::history(db, requester, channel_id, anchor)
    })
    .await?;
    let page = ServerMessage::History(History {
        channel_id,
        messages: found.messages,
        older: found.older,
        newer: found.newer,
        reactions: found.reactions,
        pins: found.pins,
    });
    send_to_caller(context, caller, page).await
}

/// `mark_read`: advances the last read message of the channel (F35); in a
/// conversation, the reading is published if it moved (F328).
pub(crate) async fn mark_read(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let place = run(context, move |db| {
        store::mark_read(db, requester, channel_id, message_id)
    })
    .await?;
    match place {
        Place::Layout => Ok(()),
        Place::Conversation(_) => {
            crate::direct::publish_reads(context, caller.user_id, Some(channel_id)).await
        }
    }
}

/// Unread counts of the user, posterior to their arrival (F35, F56), before
/// filtering the channels they do not see.
pub(crate) async fn unread_for(
    context: &Context,
    user: UserId,
    floor: HistoryFloor,
) -> Result<Vec<UnreadCount>, ErrorCode> {
    run(context, move |db| Ok(db.unread_counts(user, floor)?)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{Nickname, OnlineUser, Role};

    /// F114: the role comes from the registry; a demoted admin whose
    /// session does not know it yet no longer has the right to `@tous`.
    #[test]
    fn the_registry_role_wins_over_the_session_one() {
        let floor = HistoryFloor::new(3);
        let known = Viewer::new(Role::Admin, floor);
        let user = OnlineUser {
            user_id: UserId::new(1).unwrap(),
            nickname: Nickname::new("alice").unwrap(),
            role: Role::Member,
            status: disvoice_protocol::Status::Online,
            avatar: None,
        };
        let session = OnlineSession {
            guest: disvoice_protocol::ChannelId::new(7).ok(),
            ..OnlineSession::new(user, floor)
        };
        let current = current_viewer(known, Some(&session));
        assert_eq!(current.role, Role::Member);
        assert_eq!(current.guest, disvoice_protocol::ChannelId::new(7).ok());
        assert_eq!(current_viewer(known, None), known);
    }
}
