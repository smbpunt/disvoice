//! What a launch of music or video asks of the chat (F516, F518): the right
//! to write where it is asked for, the refusals being those of
//! `send_message`, and the video of a message.

use disvoice_protocol::{ChannelId, ErrorCode, MessageId, VideoId, YoutubeLink};

use super::place::{ChannelLookup, policy_for, require_readable};
use super::store::{ChatError, MessageReader, Requester};
use super::{current_requester, run};
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::rights::direct::Use;
use crate::rights::{self, Place, authorize};

/// Refuses a caller who cannot write in `channel`, and any conversation: a
/// launch never comes from a private message nor a group (F516).
pub(crate) async fn require_writable(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    run(context, move |db| writable(db, requester, channel)).await
}

fn writable<S: ChannelLookup>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
) -> Result<(), ChatError> {
    let policy = policy_for(store, channel, requester.user_id)?.ok_or(ChatError::NotFound)?;
    match policy.place {
        Place::Layout => {}
        Place::Conversation(_) => return Err(ChatError::InvalidState),
    }
    let viewer = requester.viewer;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    Ok(())
}

/// The video that the shown preview of `message` designates ("Watch
/// together", F518). A message that the caller does not read, or of another
/// channel than `channel`, answers as an unknown one; `invalid_state` if it
/// shows no preview of a video.
pub(crate) async fn shown_video(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
    message: MessageId,
) -> Result<VideoId, ErrorCode> {
    let requester = current_requester(context, caller).await?;
    run(context, move |db| {
        video_of(db, requester, (channel, message))
    })
    .await
}

fn video_of<S: ChannelLookup + MessageReader>(
    store: &S,
    requester: Requester,
    (channel, message): (ChannelId, MessageId),
) -> Result<VideoId, ChatError> {
    let (message, _) = require_readable(store, requester, message, Use::Read)?;
    if message.channel_id != channel {
        return Err(ChatError::NotFound);
    }
    let preview = message.link_preview.ok_or(ChatError::InvalidState)?;
    match YoutubeLink::parse(preview.address().as_str()) {
        Ok(YoutubeLink::Video(video)) => Ok(video),
        Ok(YoutubeLink::Playlist(_)) | Err(_) => Err(ChatError::InvalidState),
    }
}
