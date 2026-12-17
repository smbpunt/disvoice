//! Limits of an upload and shares of the storage, in pure logic. The limits
//! are checked in the transaction that reserves the upload (F233, F234,
//! F259): size of the file, number of uploads pending for the session, then
//! the total quota and the quota of the member. The alert (F260) is the
//! share of the total quota or of the disk in use.

use disvoice_protocol::{
    ErrorCode, FileLimits, FileSize, MAX_PENDING_UPLOADS, MaxFileSize, NearLimit, Percent,
    QuotaBytes, QuotaScope, STORAGE_ALERT_PERCENT, StorageAlert, StorageLimits,
};

/// Limits of a server never set: 10 MiB per file, no quota (F259).
pub(crate) fn default_limits() -> StorageLimits {
    StorageLimits {
        max_file_bytes: FileLimits::default().max_file_bytes,
        total_quota_bytes: None,
        member_quota_bytes: None,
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
    /// The session already has `MAX_PENDING_UPLOADS` uploads pending.
    TooManyUploads,
    /// The total quota or the quota of the member would be exceeded.
    Quota(QuotaScope),
}

impl From<LimitRefusal> for ErrorCode {
    fn from(refusal: LimitRefusal) -> Self {
        match refusal {
            LimitRefusal::TooLarge(max_bytes) => ErrorCode::FileTooLarge { max_bytes },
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
    /// Size of the files of the messages of the member, plus their pending
    /// uploads.
    pub(crate) member: u64,
}

/// Upload asked: its file and thumbnail sizes, the uploads already pending
/// for its session, and whether its sender is bound by the member quota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Asked {
    /// Size of the file.
    pub(crate) size: FileSize,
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
    if size > limits.max_file_bytes.get() {
        return Err(LimitRefusal::TooLarge(limits.max_file_bytes));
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
        thumbnail,
        pending: 0,
        member_bound: false,
    };
    check(asked, limits, Usage { server, member: 0 })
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

/// Alert of `used` bytes on the disk under the total quota, and of the disk
/// (unknown: `None`): near the limit from `STORAGE_ALERT_PERCENT` of either.
pub(crate) fn alert(used: u64, total: Option<QuotaBytes>, disk: Option<DiskSpace>) -> StorageAlert {
    let quota = total.and_then(|total| share(used, total.get()));
    let disk = disk.and_then(|disk| share(disk.total.saturating_sub(disk.free), disk.total));
    let reached = |percent: Option<Percent>| {
        percent.is_some_and(|percent| percent.get() >= STORAGE_ALERT_PERCENT)
    };
    if !reached(quota) && !reached(disk) {
        return StorageAlert::None;
    }
    NearLimit::new(quota, disk).map_or(StorageAlert::None, StorageAlert::NearLimit)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::DEFAULT_MAX_FILE_BYTES;

    use super::*;

    fn asked(bytes: u64, pending: usize, member_bound: bool) -> Asked {
        Asked {
            size: FileSize::new(bytes).unwrap(),
            thumbnail: 0,
            pending,
            member_bound,
        }
    }

    fn quotas(total: Option<u64>, member: Option<u64>) -> StorageLimits {
        StorageLimits {
            total_quota_bytes: total.map(|bytes| QuotaBytes::new(bytes).unwrap()),
            member_quota_bytes: member.map(|bytes| QuotaBytes::new(bytes).unwrap()),
            ..default_limits()
        }
    }

    /// F234: 10 MiB accepted, one byte more refused, with the limit.
    #[test]
    fn the_default_size_is_10_mib() {
        let limits = default_limits();
        let none = Usage::default();
        assert_eq!(
            check(asked(DEFAULT_MAX_FILE_BYTES, 0, true), limits, none),
            Ok(())
        );
        let refused = check(asked(DEFAULT_MAX_FILE_BYTES + 1, 0, true), limits, none);
        assert_eq!(
            refused.map_err(ErrorCode::from),
            Err(ErrorCode::FileTooLarge {
                max_bytes: limits.max_file_bytes
            })
        );
    }

    #[test]
    fn the_tenth_pending_upload_is_the_last() {
        let (limits, none) = (default_limits(), Usage::default());
        assert_eq!(
            check(asked(1, MAX_PENDING_UPLOADS - 1, true), limits, none),
            Ok(())
        );
        let refused = check(asked(1, MAX_PENDING_UPLOADS, true), limits, none);
        assert_eq!(refused, Err(LimitRefusal::TooManyUploads));
    }

    /// F259: a quota exactly full is accepted, one byte more is not; the
    /// thumbnail counts in the total quota only.
    #[test]
    fn quotas_refuse_one_byte_too_many() {
        let limits = quotas(Some(100), Some(50));
        let used = Usage {
            server: 60,
            member: 10,
        };
        assert_eq!(check(asked(40, 0, true), limits, used), Ok(()));
        let server = check(asked(41, 0, true), limits, used);
        assert_eq!(server, Err(LimitRefusal::Quota(QuotaScope::Server)));
        let with_thumbnail = Asked {
            thumbnail: 1,
            ..asked(40, 0, true)
        };
        assert_eq!(
            check(with_thumbnail, limits, used),
            Err(LimitRefusal::Quota(QuotaScope::Server))
        );
        let member = Usage {
            server: 0,
            member: 10,
        };
        assert_eq!(check(asked(40, 0, true), limits, member), Ok(()));
        let refused = check(asked(41, 0, true), limits, member);
        assert_eq!(refused, Err(LimitRefusal::Quota(QuotaScope::Member)));
        // Admins are not bound by the member quota.
        assert_eq!(check(asked(41, 0, false), limits, member), Ok(()));
        assert_eq!(check(asked(41, 0, true), default_limits(), member), Ok(()));
    }

    /// F250, F259: a stored GIF adds nothing to the disk; the member quota
    /// counts its size, exactly full accepted.
    #[test]
    fn a_stored_file_counts_for_the_member_only() {
        let limits = quotas(Some(100), Some(50));
        let size = FileSize::new(40).unwrap();
        let usage = |server, member| Usage { server, member };
        assert_eq!(check_stored(size, true, limits, usage(100, 10)), Ok(()));
        assert_eq!(
            check_stored(size, true, limits, usage(101, 10)),
            Err(LimitRefusal::Quota(QuotaScope::Server))
        );
        assert_eq!(
            check_stored(size, true, limits, usage(0, 11)),
            Err(LimitRefusal::Quota(QuotaScope::Member))
        );
        assert_eq!(check_stored(size, false, limits, usage(0, 11)), Ok(()));
    }

    /// F274: an import of the drop folder counts its file and thumbnail in
    /// the total quota, exactly full accepted; never the member quota.
    #[test]
    fn a_library_import_counts_in_the_total_quota_only() {
        let limits = quotas(Some(100), Some(1));
        let size = FileSize::new(40).unwrap();
        assert_eq!(check_library((size, 10), limits, 50), Ok(()));
        assert_eq!(
            check_library((size, 10), limits, 51),
            Err(LimitRefusal::Quota(QuotaScope::Server))
        );
        let large = FileSize::new(DEFAULT_MAX_FILE_BYTES + 1).unwrap();
        assert!(matches!(
            check_library((large, 0), default_limits(), 0),
            Err(LimitRefusal::TooLarge(_))
        ));
    }

    /// A quota is stored as a signed 64-bit integer: 2^63 - 1 bytes at
    /// most.
    #[test]
    fn the_largest_quota_fits_the_database() {
        let at = QuotaBytes::new(MAX_STORED_QUOTA).unwrap();
        let above = QuotaBytes::new(MAX_STORED_QUOTA + 1).unwrap();
        assert!(storable(at));
        assert!(!storable(above));
        let limits = StorageLimits {
            member_quota_bytes: Some(above),
            ..default_limits()
        };
        assert!(!storable_limits(&limits));
        assert!(storable_limits(&default_limits()));
    }

    /// F260: 79 % gives nothing, 80 % of the quota or of the disk alerts.
    #[test]
    fn the_alert_starts_at_80_percent() {
        let quota = QuotaBytes::new(1000).ok();
        assert_eq!(alert(799, quota, None), StorageAlert::None);
        let StorageAlert::NearLimit(near) = alert(800, quota, None) else {
            panic!("alert expected");
        };
        assert_eq!(near.quota().map(Percent::get), Some(80));
        assert_eq!(near.disk(), None);
        let disk = |free| Some(DiskSpace { free, total: 100 });
        assert_eq!(alert(0, None, disk(21)), StorageAlert::None);
        let StorageAlert::NearLimit(near) = alert(10, quota, disk(20)) else {
            panic!("alert expected");
        };
        assert_eq!(near.quota().map(Percent::get), Some(1));
        assert_eq!(near.disk().map(Percent::get), Some(80));
        // Beyond the quota, the share stays at 100 %.
        let StorageAlert::NearLimit(full) = alert(5000, quota, None) else {
            panic!("alert expected");
        };
        assert_eq!(full.quota().map(Percent::get), Some(100));
        let empty_disk = Some(DiskSpace { free: 0, total: 0 });
        assert_eq!(alert(0, None, empty_disk), StorageAlert::None);
    }
}
