//! The link preview of a message as the chat changes it: removed by its
//! author, or by whoever moderates the messages and reads it (F394, F395, F428), and
//! replaced or gone after an edit that changes the first link (F397).
//! The message itself does not change and is not marked edited.

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, LinkPreviewEvent, MessageId, ServerMessage, UserId,
};

use super::place::{ChannelLookup, policy_for, require_readable};
use super::store::{ChatError, MessageReader, PreviewChange, Requester};
use super::{About, broadcast, run_as};
use crate::link_preview::settings::PreviewSettingsReader;
use crate::link_preview::store::{PreviewLookup, PreviewRemover, PreviewSubjects};
use crate::link_preview::stored::PreviewState;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::Use;
use crate::rights::{self, Gesture, Ownership};
use crate::roles::RolesReader;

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
/// the preview of another is for whoever moderates the messages, never in a
/// conversation (`forbidden`, F600). No preview
/// to remove (none, already removed, or the previews disabled): accepted
/// without effect, whatever the state of a load (F424).
fn remove<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<Removed>, ChatError>
where
    S: ChannelLookup
        + RolesReader
        + MessageReader
        + PreviewSettingsReader
        + PreviewSubjects
        + PreviewLookup
        + PreviewRemover,
{
    let (message, policy) = require_readable(store, requester, id, Use::Withdraw)?;
    let ownership = Ownership::of(requester.user_id, message.author_id);
    let (by, author) = (requester.user_id, message.author_id);
    let roles = store.roles_now()?;
    rights::authorize_on_message(&roles, (by, author), policy, Gesture::RemovePreview)?;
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
    let removed = run_as(context, caller, move |db, requester| {
        remove(db, requester, message_id)
    })
    .await?;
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
