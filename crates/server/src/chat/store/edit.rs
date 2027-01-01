//! Edit of a message (F33, F238) and what it does to its link preview
//! (F397): the first link of the old text is compared with that of the new
//! one, both read by the formatting of the place (`first_link_of`, the
//! function that the write of a preview checks again). Same link: nothing
//! moves, no load. Another link, or none: the old preview, or its removal
//! mark, goes with its pictures, and the new link is loaded as for a new
//! message. Previews disabled, the old one goes the same (it no longer
//! belongs to the message) but nothing is announced: no preview is sent
//! while they are disabled (F399).

use disvoice_protocol::{ChannelAction, ChatMessage, FeatureState, MessageId, Timestamp};

use super::super::attachments::{AttachmentWriter, MessageChange, check_change};
use super::super::place::{ChannelLookup, require_message, require_readable};
use super::{
    Action, ChatError, MentionDirectory, MessageReader, MessageWriter, Requester, mentions_of,
};
use crate::link_preview::settings::PreviewSettingsReader;
use crate::link_preview::store::{PreviewLookup, PreviewRemover, PreviewSubjects, Subject};
use crate::link_preview::stored::PreviewState;
use crate::members::{Reader, TraceReader};
use crate::provisioning::Atomic;
use crate::rights::direct::Use;
use crate::rights::{Company, Ownership, authorize_in, authorize_there};
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// What an edit did to the link preview of its message (F397).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PreviewChange {
    /// A shown preview went, previews enabled: its readers must hear it.
    pub(crate) removed: bool,
    /// Pictures of the old preview lost a reference.
    pub(crate) pictures: bool,
    /// The new first link is to load.
    pub(crate) load: bool,
}

/// An edited message, as stored, and what became of its preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edited {
    /// The message after the edit.
    pub(crate) message: ChatMessage,
    /// Its preview.
    pub(crate) preview: PreviewChange,
}

/// Edits the text of a message of `requester` and removes files from it
/// (F33, F238); its mentions are recomputed, and its preview follows its
/// first link (F397), in the same transaction. The requester sees `company`
/// in voice. A reply always replies to
/// the same message (F211).
pub(crate) fn edit<S>(
    store: &mut S,
    (requester, company): (Requester, &Company),
    id: MessageId,
    change: &MessageChange,
    now: Timestamp,
) -> Result<Edited, ChatError>
where
    S: ChannelLookup
        + MessageReader
        + MessageWriter
        + MentionDirectory
        + AttachmentWriter
        + PreviewSubjects
        + PreviewLookup
        + PreviewRemover
        + PreviewSettingsReader
        + RolesReader
        + TraceReader
        + Atomic,
{
    let (message, policy) =
        require_readable(store, requester, id, Use::Write(requester.viewer.powers))?;
    let ownership = Ownership::of(requester.user_id, message.author_id);
    let powers = requester.viewer.powers;
    authorize_in(powers, policy, Action::EditMessage(ownership))?;
    let (viewer, channel) = (requester.viewer, message.channel_id);
    authorize_there(viewer, channel, policy, ChannelAction::Write)?;
    let author = Reader {
        user: requester.user_id,
        viewer,
        company,
    };
    check_change(&message, change)?;
    let body = change.body.as_ref();
    let place = (message.channel_id, policy);
    store.atomically(|store| {
        let before = store.preview_subject(id)?;
        store.update_message(id, body, now)?;
        store.detach(id, &change.remove)?;
        let mentions = mentions_of(store, author, body, place, id)?;
        store.set_mentions(id, &mentions)?;
        let preview = follow_first_link(store, id, before)?;
        let message = require_message(store, id)?;
        Ok(Edited { message, preview })
    })
}

/// The preview of message `id` after its text changed, `before` being the
/// message as the preview saw it before (F397).
fn follow_first_link<S>(
    store: &mut S,
    id: MessageId,
    before: Option<Subject>,
) -> Result<PreviewChange, StoreError>
where
    S: PreviewSubjects + PreviewLookup + PreviewRemover + PreviewSettingsReader,
{
    let (Some(before), Some(after)) = (before, store.preview_subject(id)?) else {
        return Ok(PreviewChange::default());
    };
    if before.link == after.link {
        // The preview stays, a removed one does not come back, a failed one
        // is not tried again: no connection (R4).
        return Ok(PreviewChange::default());
    }
    let pictures = store.holds_preview_pictures(id)?;
    if before.preview.is_some() {
        store.forget_preview(id)?;
    }
    let enabled = store.preview_settings()?.state() == FeatureState::Enabled;
    Ok(PreviewChange {
        removed: enabled && before.preview == Some(PreviewState::Shown),
        pictures,
        load: after.link.is_some(),
    })
}
