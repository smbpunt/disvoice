//! Limits of an upload and shares of the storage, in pure logic. The limits
//! are checked in the transaction that reserves the upload (F233, F234,
//! F259, F299): size of the file (256 KiB for a profile picture, 1 MiB for the
//! background image of the theme of the server), number of
//! uploads pending for the session, then the total quota and the quota of
//! the member. The alert (F260) is the
//! share of the total quota or of the disk in use, from the threshold set
//! by the admins (F267). The total quota may be set by the environment of
//! the server, which locks it (F271).

use disvoice_protocol::{
    AlertPercent, AvatarSize, ErrorCode, FileLimits, FileSize, MAX_AVATAR_BYTES,
    MAX_PENDING_UPLOADS, MAX_THEME_BACKGROUND_BYTES, MaxFileSize, NearLimit, Percent, QuotaBytes,
    QuotaScope, QuotaSource, StorageAlert, StorageLimits,
};

/// Limits of a server never set: 10 MiB per file, no quota, alert at 80 %
/// (F259, F267).
pub(crate) fn default_limits() -> StorageLimits {
    StorageLimits {
        max_file_bytes: FileLimits::default().max_file_bytes,
        total_quota_bytes: None,
        member_quota_bytes: None,
        alert_percent: AlertPercent::DEFAULT,
    }
}

/// Who sets the total quota (F271).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TotalQuota {
    /// The admins, through the protocol, the configuration file or the MCP.
    #[default]
    Settings,
    /// An environment variable of the server, with this value: it is
    /// written in the settings at startup and nothing else changes it.
    Environment(QuotaBytes),
}

/// A change of the total quota refused: it is set by the environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the total quota is set by the environment of the server")]
pub(crate) struct TotalQuotaLocked;

impl From<TotalQuotaLocked> for ErrorCode {
    fn from(_: TotalQuotaLocked) -> Self {
        ErrorCode::TotalQuotaLocked
    }
}

impl TotalQuota {
    /// Where the total quota comes from, as told to the admins.
    pub(crate) fn source(self) -> QuotaSource {
        match self {
            TotalQuota::Settings => QuotaSource::Settings,
            TotalQuota::Environment(_) => QuotaSource::Environment,
        }
    }

    /// Accepts settings whose total quota is `asked`: any value when the
    /// admins set it, only the value of the environment otherwise (the
    /// other settings may still change along with it).
    pub(crate) fn allows(self, asked: Option<QuotaBytes>) -> Result<(), TotalQuotaLocked> {
        match self {
            TotalQuota::Settings => Ok(()),
            TotalQuota::Environment(value) if asked == Some(value) => Ok(()),
            TotalQuota::Environment(_) => Err(TotalQuotaLocked),
        }
    }

    /// `limits` with the total quota of the environment, if it sets it;
    /// `None` when they already have it.
    pub(crate) fn imposed(self, limits: StorageLimits) -> Option<StorageLimits> {
        match self {
            TotalQuota::Environment(value) if limits.total_quota_bytes != Some(value) => {
                Some(StorageLimits {
                    total_quota_bytes: Some(value),
                    ..limits
                })
            }
            TotalQuota::Settings | TotalQuota::Environment(_) => None,
        }
    }
}

/// Largest quota the database holds, in bytes: its integers are signed on
/// 64 bits.
pub(crate) const MAX_STORED_QUOTA: u64 = i64::MAX.unsigned_abs();

/// Does the database hold this quota? A larger one is refused where it
/// comes in: the request or the configuration file.
pub(crate) fn storable(quota: QuotaBytes) -> bool {
    quota.get() <= MAX_STORED_QUOTA
}

/// Do the database hold these limits?
pub(crate) fn storable_limits(limits: &StorageLimits) -> bool {
    let quotas = [limits.total_quota_bytes, limits.member_quota_bytes];
    quotas.into_iter().flatten().all(storable)
}

/// Upload refused by a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimitRefusal {
    /// The file is above the maximum size.
    TooLarge(MaxFileSize),
    /// The profile picture is above 256 KiB (F298).
    AvatarTooLarge,
    /// The background image is above 1 MiB (F507).
    BackgroundTooLarge,
    /// The session already has `MAX_PENDING_UPLOADS` uploads pending.
    TooManyUploads,
    /// The total quota or the quota of the member would be exceeded.
    Quota(QuotaScope),
}

impl From<LimitRefusal> for ErrorCode {
    fn from(refusal: LimitRefusal) -> Self {
        match refusal {
            LimitRefusal::TooLarge(max_bytes) => ErrorCode::FileTooLarge { max_bytes },
            LimitRefusal::AvatarTooLarge => match AvatarSize::new(MAX_AVATAR_BYTES) {
                Ok(max_bytes) => ErrorCode::AvatarTooLarge { max_bytes },
                // Never: the bound is the largest value of its own type.
                Err(_) => ErrorCode::Internal,
            },
            LimitRefusal::BackgroundTooLarge => ErrorCode::BackgroundTooLarge,
            LimitRefusal::TooManyUploads => ErrorCode::TooManyUploads,
            LimitRefusal::Quota(scope) => ErrorCode::StorageQuotaReached { scope },
        }
    }
}

/// Bytes already counted against each quota, pending uploads included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    /// Bytes on the disk (files, thumbnails), plus the parts still to
    /// receive of the pending uploads.
    pub(crate) server: u64,
    /// Size of the files of the messages of the member, of their profile
    /// picture and of their pending uploads; for a new profile picture, the
    /// current one is left out, since it is about to be replaced (F299).
    pub(crate) member: u64,
}

/// Which maximum size an upload is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SizeBound {
    /// The maximum size of a file, set by the admins (F234).
    File,
    /// 256 KiB, for a profile picture (F298).
    Avatar,
    /// 1 MiB, for the background image of the theme of the server (F507).
    Background,
}

/// Upload asked: its file and thumbnail sizes, the maximum size it is held
/// to, the uploads already pending for its session, and whether its sender
/// is bound by the member quota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Asked {
    /// Size of the file.
    pub(crate) size: FileSize,
    /// Maximum size it is held to.
    pub(crate) bound: SizeBound,
    /// Size of its thumbnail; 0 for a file without one.
    pub(crate) thumbnail: u64,
    /// Uploads pending for the session.
    pub(crate) pending: usize,
    /// The sender is bound by the member quota (`rights`).
    pub(crate) member_bound: bool,
}

/// Accepts `asked` under `limits`, with `usage` already counted. A quota is
/// reached when the upload would take it beyond its value: exactly full is
/// accepted.
pub(crate) fn check(asked: Asked, limits: StorageLimits, usage: Usage) -> Result<(), LimitRefusal> {
    let size = asked.size.get();
    match asked.bound {
        SizeBound::File if size > limits.max_file_bytes.get() => {
            return Err(LimitRefusal::TooLarge(limits.max_file_bytes));
        }
        SizeBound::Avatar if size > MAX_AVATAR_BYTES => return Err(LimitRefusal::AvatarTooLarge),
        SizeBound::Background if size > MAX_THEME_BACKGROUND_BYTES => {
            return Err(LimitRefusal::BackgroundTooLarge);
        }
        SizeBound::File | SizeBound::Avatar | SizeBound::Background => {}
    }
    if asked.pending >= MAX_PENDING_UPLOADS {
        return Err(LimitRefusal::TooManyUploads);
    }
    let on_disk = size.saturating_add(asked.thumbnail);
    if exceeds(usage.server, on_disk, limits.total_quota_bytes) {
        return Err(LimitRefusal::Quota(QuotaScope::Server));
    }
    if asked.member_bound && exceeds(usage.member, size, limits.member_quota_bytes) {
        return Err(LimitRefusal::Quota(QuotaScope::Member));
    }
    Ok(())
}

/// Accepts a file already on the disk, a GIF of the library sent by
/// `send_gif` (F250), of `size` bytes: it adds nothing to the disk, so the
/// total quota only refuses it when the disk is already beyond it; the
/// member quota counts it like any file (F259).
pub(crate) fn check_stored(
    size: FileSize,
    member_bound: bool,
    limits: StorageLimits,
    usage: Usage,
) -> Result<(), LimitRefusal> {
    if exceeds(usage.server, 0, limits.total_quota_bytes) {
        return Err(LimitRefusal::Quota(QuotaScope::Server));
    }
    if member_bound && exceeds(usage.member, size.get(), limits.member_quota_bytes) {
        return Err(LimitRefusal::Quota(QuotaScope::Member));
    }
    Ok(())
}

/// Accepts a file imported into the GIF library without a sender (the
/// drop folder, F274): `size` bytes and a thumbnail of `thumbnail` bytes,
/// the maximum size and the total quota as for an upload; no member quota
/// (F253), nothing pending.
pub(crate) fn check_library(
    (size, thumbnail): (FileSize, u64),
    limits: StorageLimits,
    server: u64,
) -> Result<(), LimitRefusal> {
    let asked = Asked {
        size,
        bound: SizeBound::File,
        thumbnail,
        pending: 0,
        member_bound: false,
    };
    check(asked, limits, Usage { server, member: 0 })
}

/// May `added` bytes of preview pictures be written, with `server` bytes
/// already counted (F389)? Only the total quota bounds them: they belong
/// to no member.
pub(crate) fn fits_total(added: u64, limits: StorageLimits, server: u64) -> bool {
    !exceeds(server, added, limits.total_quota_bytes)
}

fn exceeds(used: u64, added: u64, quota: Option<QuotaBytes>) -> bool {
    quota.is_some_and(|quota| used.saturating_add(added) > quota.get())
}

/// Space of the disk that carries the data folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiskSpace {
    /// Free bytes.
    pub(crate) free: u64,
    /// Total bytes.
    pub(crate) total: u64,
}

/// Share of `total` used by `used`, rounded down, at most 100.
fn share(used: u64, total: u64) -> Option<Percent> {
    if total == 0 {
        return None;
    }
    let percent = u128::from(used) * 100 / u128::from(total);
    Percent::new(u64::try_from(percent.min(100)).unwrap_or(100)).ok()
}

/// Alert of `used` bytes on the disk under the total quota of `limits`, and
/// of the disk (unknown: `None`): near the limit from the threshold of
/// `limits` for either (F260, F267).
pub(crate) fn alert(used: u64, limits: StorageLimits, disk: Option<DiskSpace>) -> StorageAlert {
    let threshold = limits.alert_percent;
    let quota = limits
        .total_quota_bytes
        .and_then(|total| share(used, total.get()));
    let disk = disk.and_then(|disk| share(disk.total.saturating_sub(disk.free), disk.total));
    // Refused below the threshold: no alert.
    NearLimit::new(quota, disk, threshold).map_or(StorageAlert::None, StorageAlert::NearLimit)
}

#[cfg(test)]
mod tests;
