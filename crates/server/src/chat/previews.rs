//! The link preview of a message as the chat changes it: removed by its
//! author, or by an admin who reads the message (F394, F395, F428), and
//! replaced or gone after an edit that changes the first link (F397).
//! The message itself does not change and is not marked edited.

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, LinkPreviewEvent, MessageId, ServerMessage, UserId,
};

use super::place::{ChannelLookup, policy_for, require_readable};
use super::store::{ChatError, MessageReader, PreviewChange, Requester};
use super::{About, broadcast, current_requester, run};
use crate::link_preview::settings::PreviewSettingsReader;
use crate::link_preview::store::{PreviewLookup, PreviewRemover, PreviewSubjects};
use crate::link_preview::stored::PreviewState;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::Use;
use crate::rights::{self, Ownership};

/// A preview removed, and who must hear it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Removed {
    /// Place of the message.
    channel: ChannelId,
    /// Its author, to tell when an admin removed the preview of their
    /// message and they still reach its place (F395); `None` when they
    /// removed it themselves.
    moderated: Option<UserId>,
    /// Pictures of the preview lost a reference.
    pictures: bool,
}

/// Removes the shown preview of message `id` for `requester` (F394, F395):
/// an unreadable message answers as an unknown one (`not_found`, F330),
/// the preview of another is for an admin only (`forbidden`). No preview
/// to remove (none, already removed, or the previews disabled): accepted
/// without effect, whatever the state of a load (F424).
fn remove<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<Removed>, ChatError>
where
    S: ChannelLookup
        + MessageReader
        + PreviewSettingsReader
        + PreviewSubjects
        + PreviewLookup
        + PreviewRemover,
{
    let (message, _) = require_readable(store, requester, id, Use::Withdraw)?;
    let ownership = Ownership::of(requester.user_id, message.author_id);
    rights::authorize_preview_removal(requester.viewer.role, ownership)?;
    if store.preview_settings()?.state() == FeatureState::Disabled {
        return Ok(None);
    }
    let subject = store.preview_subject(id)?;
    if subject.and_then(|subject| subject.preview) != Some(PreviewState::Shown) {
        return Ok(None);
    }
    let pictures = store.holds_preview_pictures(id)?;
    store.remove_preview(id)?;
    let (channel, author) = (message.channel_id, message.author_id);
    let moderated = match ownership {
        Ownership::Own => None,
        Ownership::Others => policy_for(store, channel, author)?.map(|_| author),
    };
    Ok(Some(Removed {
        channel,
        moderated,
        pictures,
    }))
}

/// `remove_link_preview`: removes, erases its pictures from the disk, then
/// tells the readers of the message (`link_preview_removed`) and, after an
/// admin, the author alone if connected (`link_preview_moderated`; nothing
/// is kept for an offline author, R3).
pub(crate) async fn remove_preview(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let removed = run(context, move |db| remove(db, requester, message_id)).await?;
    let Some(removed) = removed else {
        return Ok(());
    };
    if removed.pictures {
        crate::files::collect(context).await;
    }
    let channel_id = removed.channel;
    announce_removal(context, channel_id, message_id).await?;
    if let Some(author) = removed.moderated {
        let event = LinkPreviewEvent::LinkPreviewModerated {
            channel_id,
            message_id,
        };
        let sent = context
            .hub
            .send_to(author, ServerMessage::LinkPreview(event));
        sent.await.map_err(internal)?;
    }
    Ok(())
}

/// After an edit already broadcast (F397): the old preview gone for its
/// readers, its pictures erased, the new first link asked.
pub(crate) async fn follow_edit(
    context: &Context,
    (channel_id, message_id): (ChannelId, MessageId),
    author: UserId,
    change: PreviewChange,
) -> Result<(), ErrorCode> {
    if change.removed {
        announce_removal(context, channel_id, message_id).await?;
    }
    if change.load {
        context.previews.request(message_id, author);
    }
    Ok(())
}

async fn announce_removal(
    context: &Context,
    channel_id: ChannelId,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let event = LinkPreviewEvent::LinkPreviewRemoved {
        channel_id,
        message_id,
    };
    let message = ServerMessage::LinkPreview(event);
    broadcast(context, channel_id, About::Message(message_id), message).await
}
