//! `begin_upload` on the storage (F233, F251, F259, F298, F299): where the
//! upload goes, then its limits, checked and reserved in one transaction.

use disvoice_protocol::{
    BeginUpload, ErrorCode, GifLibraryState, ProfileFeatures, Timestamp, UPLOAD_TTL_SECS, UploadId,
    UploadSpec, UploadTarget, UserId,
};

use super::{Destination, FileReader, UploadDraft, UploadReader, UploadWriter, UsageReader};
use crate::chat::{ChannelLookup, admit_use, policy_for};
use crate::files::quota::{self, Asked, LimitRefusal, SizeBound, Usage};
use crate::gifs::LibraryRefusal;
use crate::provisioning::Atomic;
use crate::rights::direct::{DirectRefusal, Use};
use crate::rights::{self, Denied, PartDisabled, SessionKey, Viewer};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Refused `begin_upload`.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BeginError {
    /// Unknown or invisible channel.
    #[error("channel not found")]
    NotFound,
    /// Upload for the library refused (rights, library disabled, not a
    /// GIF).
    #[error(transparent)]
    Library(#[from] LibraryRefusal),
    /// Rights refusal (`files_not_allowed`, guest).
    #[error(transparent)]
    Denied(#[from] Denied),
    /// Profile pictures are disabled by the server (F312).
    #[error(transparent)]
    PartDisabled(#[from] PartDisabled),
    /// The conversation refuses writing (F332, F336, F339, F340).
    #[error("conversation refused: {0:?}")]
    Direct(DirectRefusal),
    /// Size or number of uploads.
    #[error("limit reached: {0:?}")]
    Limit(LimitRefusal),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<BeginError> for ErrorCode {
    fn from(error: BeginError) -> Self {
        match error {
            BeginError::NotFound => ErrorCode::NotFound,
            BeginError::Library(refusal) => refusal.into(),
            BeginError::Denied(denied) => denied.into(),
            BeginError::PartDisabled(disabled) => disabled.into(),
            BeginError::Direct(refusal) => refusal.into(),
            BeginError::Limit(refusal) => refusal.into(),
            BeginError::Store(error) => crate::net::internal(error),
        }
    }
}

/// `begin_upload` (F233, F251, F259, F298): in one transaction, checks in
/// this order the right to send files in the channel (or to import into
/// the GIF library, or that profile pictures are enabled), the size, the
/// number of uploads of the session and the quotas, then reserves the
/// upload. The pending uploads count in the quotas: two uploads asked at
/// once never both pass under a quota that accepts only one. An upload for
/// the library is not in the member quota (F253); for a profile picture,
/// the current picture of the member is left out of it (F299).
pub(crate) fn begin<S>(
    store: &mut S,
    (owner, viewer): (SessionKey, Viewer),
    request: BeginUpload,
    now: Timestamp,
) -> Result<UploadId, BeginError>
where
    S: ChannelLookup
        + FileReader
        + UploadReader
        + UploadWriter
        + UsageReader
        + SettingsStore
        + Atomic,
{
    store.atomically(|store| {
        let settings = store.server_settings()?;
        let (target, file) = request.into_parts();
        let parts = (settings.gif_library, settings.profile_features);
        let requester = (owner.user, viewer, now);
        let destination = destination(store, requester, target, &file, parts)?;
        let asked = Asked {
            size: file.size,
            bound: bound_of(destination),
            thumbnail: file.content.thumbnail_size().map_or(0, |t| t.get()),
            pending: store.pending_count(owner)?,
            member_bound: rights::bound_by_member_quota(viewer.role),
        };
        let usage = Usage {
            server: store.server_usage()?,
            member: member_usage(store, owner, destination)?,
        };
        quota::check(asked, settings.limits, usage).map_err(BeginError::Limit)?;
        let lifetime = i64::try_from(UPLOAD_TTL_SECS * 1000).unwrap_or(i64::MAX);
        let draft = UploadDraft {
            owner,
            destination,
            spec: file,
            expires_at: Timestamp(now.0.saturating_add(lifetime)),
        };
        Ok(store.insert_upload(&draft)?)
    })
}

/// Maximum size of an upload for `destination`.
fn bound_of(destination: Destination) -> SizeBound {
    match destination {
        Destination::Channel(_) | Destination::GifLibrary => SizeBound::File,
        Destination::Avatar => SizeBound::Avatar,
    }
}

/// Bytes of the member counted against their quota: for a new profile
/// picture, without the current one, which it replaces (F299).
fn member_usage<S: UsageReader>(
    store: &S,
    owner: SessionKey,
    destination: Destination,
) -> Result<u64, StoreError> {
    let usage = store.member_usage(owner.user)?;
    match destination {
        Destination::Channel(_) | Destination::GifLibrary => Ok(usage),
        Destination::Avatar => Ok(usage.saturating_sub(store.avatar_bytes(owner.user)?)),
    }
}

/// Where `user`, seen as `viewer`, may send the upload of `file` at `now`:
/// a channel where they may send files (F236) or a conversation they take
/// part in and may write to (F317, F332, F336, F340), the library if they
/// manage it, it is enabled
/// and the file is announced as a GIF (F251), or their profile picture
/// while pictures are enabled (F298, F312).
fn destination<S: ChannelLookup + FileReader>(
    store: &S,
    (user, viewer, now): (UserId, Viewer, Timestamp),
    target: UploadTarget,
    file: &UploadSpec,
    (library, profile): (GifLibraryState, ProfileFeatures),
) -> Result<Destination, BeginError> {
    match target {
        UploadTarget::Channel { channel_id } => {
            let policy = policy_for(store, channel_id, user)?.ok_or(BeginError::NotFound)?;
            let files = store.file_policy(channel_id)?.ok_or(BeginError::NotFound)?;
            rights::authorize_files(viewer, channel_id, policy, files)?;
            admit_use(store, (channel_id, policy), (user, now), Use::Write)?
                .map_err(BeginError::Direct)?;
            Ok(Destination::Channel(channel_id))
        }
        UploadTarget::GifLibrary => {
            crate::gifs::admit_import(viewer.role, library, &file.content)?;
            Ok(Destination::GifLibrary)
        }
        UploadTarget::Avatar => {
            rights::require_part(profile.photos)?;
            Ok(Destination::Avatar)
        }
        // Provisional (T119): refused with `invalid_state` before reaching
        // the store, until T128.
        UploadTarget::ServerPhoto => Err(BeginError::NotFound),
    }
}
