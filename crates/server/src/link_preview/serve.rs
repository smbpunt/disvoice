//! Who downloads a picture of a preview (F388, F428): a session that may
//! read its message now, while the previews are enabled; nobody else, and
//! the answer does not tell why.

use disvoice_protocol::{PreviewPictureId, Timestamp, UserId};

use super::settings::PreviewSettingsReader;
use super::store::PreviewLookup;
use crate::chat::{ChannelLookup, admit_use, policy_for};
use crate::files::BlobHash;
use crate::rights::direct::Use;
use crate::rights::{self, Viewer};
use crate::storage::StoreError;

/// Content of picture `id` that `user`, seen as `viewer`, may download at
/// `now`; `None` for an unknown picture as for an unreadable one, one of a
/// removed preview, or any while the previews are disabled.
pub(crate) fn readable_preview<S>(
    store: &S,
    (user, viewer): (UserId, Viewer),
    id: &PreviewPictureId,
    now: Timestamp,
) -> Result<Option<BlobHash>, StoreError>
where
    S: PreviewSettingsReader + PreviewLookup + ChannelLookup,
{
    let Some(owner) = store.preview_picture(id)? else {
        return Ok(None);
    };
    let Some(policy) = policy_for(store, owner.channel, user)? else {
        return Ok(None);
    };
    let state = store.preview_settings()?.state();
    if !rights::can_read_preview(state, viewer, policy, owner.message) {
        return Ok(None);
    }
    let place = (owner.channel, policy);
    if admit_use(store, place, (user, now), Use::Read)?.is_err() {
        return Ok(None);
    }
    Ok(Some(owner.hash))
}
