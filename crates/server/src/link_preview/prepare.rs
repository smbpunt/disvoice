//! A demand of preview on the database thread, before any load: is there a
//! link to preview, may it have one, and is a recent preview of the same
//! link there to reuse (F392)? A reused preview is written at once and
//! counts in no limit (F420).

use disvoice_protocol::{ChannelId, MessageId, PreviewUrl, Timestamp};

use super::link::Link;
use super::log::{Cause, Logged, Place};
use super::pipeline::Job;
use super::settings::PreviewSettings;
use super::store::{self, PreviewStore, Written};
use crate::chat::{ChannelLookup, ChatPlace};
use crate::storage::StoreError;

/// What to do of a demand.
#[derive(Debug)]
pub(crate) enum Prepared {
    /// Nothing: previews disabled, message gone, no link, or a preview
    /// already decided.
    Nothing,
    /// No preview, for this cause.
    Refused(Logged, Cause),
    /// A recent preview was reused.
    Reused(Logged, Written),
    /// The link is to load.
    Load(Logged, Box<Job>),
}

/// Where the message is, for the log; `None` for a place that is gone.
fn place_of<S: ChannelLookup>(store: &S, channel: ChannelId) -> Result<Option<Place>, StoreError> {
    Ok(match store.chat_place(channel)? {
        Some(ChatPlace::Channel(_)) => Some(Place::Channel),
        Some(ChatPlace::Conversation(_)) => Some(Place::Conversation),
        None => None,
    })
}

/// The link of `url` if it is usable and the settings let it be loaded,
/// with its host for the log; the refusal otherwise (F398, F402).
fn checked(
    mut logged: Logged,
    url: &PreviewUrl,
    settings: &PreviewSettings,
) -> Result<(Logged, Link), (Logged, Cause)> {
    let Some(link) = Link::new(url.clone()) else {
        return Err((logged, Cause::Unusable));
    };
    logged.host = Some(link.host().clone());
    if settings.blocks(link.host().as_str()) {
        return Err((logged, Cause::Blocked));
    }
    if !settings.admits(link.host()) {
        return Err((logged, Cause::NotAllowed));
    }
    Ok((logged, link))
}

/// Prepares the demand of message `id` at `now`.
pub(crate) fn prepare<S>(
    store: &mut S,
    id: MessageId,
    now: Timestamp,
) -> Result<Prepared, StoreError>
where
    S: PreviewStore + ChannelLookup,
{
    let settings = store.preview_settings()?;
    if settings.state() == disvoice_protocol::FeatureState::Disabled {
        return Ok(Prepared::Nothing);
    }
    let Some(subject) = store.preview_subject(id)? else {
        return Ok(Prepared::Nothing);
    };
    let (Some(url), None) = (subject.link, subject.preview) else {
        return Ok(Prepared::Nothing);
    };
    let Some(place) = place_of(store, subject.channel)? else {
        return Ok(Prepared::Nothing);
    };
    let (logged, link) = match checked(Logged::new(id, place), &url, &settings) {
        Ok(checked) => checked,
        Err((logged, cause)) => return Ok(Prepared::Refused(logged, cause)),
    };
    if let Some(found) = store::reusable(store, link.address(), now)? {
        let Ok(renamed) = found.renamed() else {
            return Ok(Prepared::Refused(logged, Cause::Disk));
        };
        let written = store::write(store, id, &url, renamed)?;
        return Ok(Prepared::Reused(logged, written));
    }
    let max_file_bytes = store.server_settings()?.limits.max_file_bytes.get();
    let job = Job {
        link,
        settings,
        max_file_bytes,
    };
    Ok(Prepared::Load(logged, Box::new(job)))
}
