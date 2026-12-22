//! The previews on the database thread: what the storage tells of the
//! message a preview is for, the reuse of a recent preview (F392), the
//! pictures served by `GET /previews` (F428), and the conditional write of
//! a preview (F391): written only if, at that moment, the previews are
//! still enabled, the message still exists with the same first link, no
//! preview was written nor removed for it, and its frame still holds it.

use disvoice_protocol::{
    ChannelId, FeatureState, LinkPreview, MessageId, PreviewAddress, PreviewPictureId, PreviewUrl,
    Timestamp,
};

use super::frame;
use super::settings::PreviewSettingsReader;
use super::stored::{PreviewState, StoredPicture, StoredPreview};
use crate::chat::MessageReader;
use crate::files::{BlobHash, UsageReader, fits_total};
use crate::provisioning::Atomic;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Reuse window of a preview (F392): 24 hours.
pub(crate) const REUSE_MS: i64 = 24 * 60 * 60 * 1000;

/// A message as a preview sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Subject {
    /// Its place.
    pub(crate) channel: ChannelId,
    /// Its first link now (F382), by the formatting of its place.
    pub(crate) link: Option<PreviewUrl>,
    /// The preview written for it, shown or removed, if any.
    pub(crate) preview: Option<PreviewState>,
}

/// Reading of the messages a preview is for.
pub(crate) trait PreviewSubjects {
    /// Message `id`; `None` once deleted.
    fn preview_subject(&self, id: MessageId) -> Result<Option<Subject>, StoreError>;
}

/// The message a picture of a preview belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PictureOwner {
    /// The message.
    pub(crate) message: MessageId,
    /// Its place.
    pub(crate) channel: ChannelId,
    /// The content of the picture.
    pub(crate) hash: BlobHash,
}

/// Reading of the stored previews.
pub(crate) trait PreviewLookup {
    /// The shown preview of the most recent message whose link has this
    /// normalized address, loaded at `since` or later (F392).
    fn reusable_preview(
        &self,
        address: &PreviewAddress,
        since: Timestamp,
    ) -> Result<Option<StoredPreview>, StoreError>;
    /// The picture of a shown preview with this identifier.
    fn preview_picture(&self, id: &PreviewPictureId) -> Result<Option<PictureOwner>, StoreError>;
    /// Does the preview of message `id` hold pictures?
    fn holds_preview_pictures(&self, id: MessageId) -> Result<bool, StoreError>;
}

/// Writing of the previews.
pub(crate) trait PreviewWriter {
    /// Is this content already stored (it then adds nothing to the disk)?
    fn knows_blob(&self, hash: &BlobHash) -> Result<bool, StoreError>;
    /// Writes the shown preview of message `id`, of link `url`, its
    /// contents recorded first if new.
    fn insert_preview(
        &mut self,
        id: MessageId,
        url: &PreviewUrl,
        preview: &StoredPreview,
    ) -> Result<(), StoreError>;
    /// Records these contents, put in place on the disk, if new: without
    /// reference, the sweep that follows erases them.
    fn record_contents(&mut self, pictures: &[StoredPicture]) -> Result<(), StoreError>;
}

/// Removal of the previews (F394, F395, F397).
pub(crate) trait PreviewRemover {
    /// Marks the preview of message `id` removed: its texts and its
    /// pictures are erased, only its link and its state stay (F394).
    fn remove_preview(&mut self, id: MessageId) -> Result<(), StoreError>;
    /// Forgets the preview of message `id`, shown or removed, with its
    /// pictures: its first link changed (F397).
    fn forget_preview(&mut self, id: MessageId) -> Result<(), StoreError>;
}

/// Why a preview obtained was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Discarded {
    /// The previews were disabled meanwhile.
    Disabled,
    /// The message was deleted meanwhile.
    Deleted,
    /// Its first link changed meanwhile.
    LinkChanged,
    /// A preview was already written, or removed, for it.
    AlreadyDecided,
    /// A direct link to an image while the total quota is reached (F389).
    Quota,
    /// The message would no longer fit in a frame with it.
    TooHeavy,
}

/// What became of a preview obtained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Written {
    /// Written: to send to the readers of the message.
    Added {
        /// Place of the message.
        channel: ChannelId,
        /// The preview, as it goes with the message.
        preview: LinkPreview,
    },
    /// Not written.
    Discarded(Discarded),
}

/// What the write needs of the storage.
pub(crate) trait PreviewStore:
    PreviewSettingsReader
    + PreviewSubjects
    + PreviewLookup
    + PreviewWriter
    + MessageReader
    + SettingsStore
    + UsageReader
    + Atomic
{
}

impl<S> PreviewStore for S where
    S: PreviewSettingsReader
        + PreviewSubjects
        + PreviewLookup
        + PreviewWriter
        + MessageReader
        + SettingsStore
        + UsageReader
        + Atomic
{
}

/// May a preview be written for message `id` of link `url` now? The
/// place of the message if so.
pub(crate) fn writable<S>(
    store: &S,
    id: MessageId,
    url: &PreviewUrl,
) -> Result<Result<ChannelId, Discarded>, StoreError>
where
    S: PreviewSettingsReader + PreviewSubjects,
{
    if store.preview_settings()?.state() == FeatureState::Disabled {
        return Ok(Err(Discarded::Disabled));
    }
    let Some(subject) = store.preview_subject(id)? else {
        return Ok(Err(Discarded::Deleted));
    };
    if subject.link.as_ref() != Some(url) {
        return Ok(Err(Discarded::LinkChanged));
    }
    if subject.preview.is_some() {
        return Ok(Err(Discarded::AlreadyDecided));
    }
    Ok(Ok(subject.channel))
}

/// The preview with its pictures if the total quota takes the new contents
/// (F389); without its pictures otherwise, `None` for a direct link to an
/// image.
fn within_quota<S>(store: &S, preview: StoredPreview) -> Result<Option<StoredPreview>, StoreError>
where
    S: PreviewWriter + SettingsStore + UsageReader,
{
    let mut added = 0u64;
    for picture in preview.content.pictures() {
        if !store.knows_blob(&picture.hash)? {
            added = added.saturating_add(picture.size);
        }
    }
    let limits = store.server_settings()?.limits;
    if added == 0 || fits_total(added, limits, store.server_usage()?) {
        return Ok(Some(preview));
    }
    let StoredPreview {
        address,
        host,
        loaded_at,
        content,
    } = preview;
    Ok(content.without_pictures().map(|content| StoredPreview {
        address,
        host,
        loaded_at,
        content,
    }))
}

fn write_now<S: PreviewStore>(
    store: &mut S,
    (id, url): (MessageId, &PreviewUrl),
    preview: StoredPreview,
) -> Result<Written, StoreError> {
    let channel = match writable(store, id, url)? {
        Ok(channel) => channel,
        Err(discarded) => return Ok(Written::Discarded(discarded)),
    };
    let Some(preview) = within_quota(store, preview)? else {
        return Ok(Written::Discarded(Discarded::Quota));
    };
    let Some(mut message) = store.message(id)? else {
        return Ok(Written::Discarded(Discarded::Deleted));
    };
    let Some(public) = preview.link_preview(url) else {
        return Err(StoreError::Corrupt(
            "preview refused by the protocol".into(),
        ));
    };
    message.link_preview = Some(public.clone());
    if !frame::fits(&message) {
        return Ok(Written::Discarded(Discarded::TooHeavy));
    }
    store.insert_preview(id, url, &preview)?;
    Ok(Written::Added {
        channel,
        preview: public,
    })
}

/// Writes the preview of message `id`, of link `url`, in one transaction,
/// if it may still be written (see the module).
pub(crate) fn write<S: PreviewStore>(
    store: &mut S,
    id: MessageId,
    url: &PreviewUrl,
    preview: StoredPreview,
) -> Result<Written, StoreError> {
    let pictures: Vec<StoredPicture> = preview.content.pictures().into_iter().cloned().collect();
    store.atomically(|store| {
        let written = write_now(store, (id, url), preview)?;
        // A preview not written leaves its contents on the disk: known, the
        // sweep that follows `files::place` erases them.
        store.record_contents(&pictures)?;
        Ok(written)
    })
}

/// The preview to reuse for a link of this address at `now` (F392): loaded
/// less than 24 hours before. To give new picture identifiers before it is
/// written again (`StoredPreview::renamed`).
pub(crate) fn reusable<S: PreviewLookup>(
    store: &S,
    address: &PreviewAddress,
    now: Timestamp,
) -> Result<Option<StoredPreview>, StoreError> {
    let since = Timestamp(now.0.saturating_sub(REUSE_MS).saturating_add(1));
    store.reusable_preview(address, since)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
