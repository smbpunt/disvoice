//! Limits, alert and total quota of the environment (F234, F259, F260,
//! F267, F271).

use disvoice_protocol::DEFAULT_MAX_FILE_BYTES;

use super::*;

fn asked(bytes: u64, pending: usize, member_bound: bool) -> Asked {
    Asked {
        size: FileSize::new(bytes).unwrap(),
        bound: SizeBound::File,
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

fn with_total(total: Option<u64>, percent: u64) -> StorageLimits {
    StorageLimits {
        alert_percent: AlertPercent::new(percent).unwrap(),
        ..quotas(total, None)
    }
}

/// F260: 79 % gives nothing, 80 % of the quota or of the disk alerts.
#[test]
fn the_alert_starts_at_80_percent() {
    let quota = with_total(Some(1000), 80);
    assert_eq!(alert(799, quota, None), StorageAlert::None);
    let StorageAlert::NearLimit(near) = alert(800, quota, None) else {
        panic!("alert expected");
    };
    assert_eq!(near.quota().map(Percent::get), Some(80));
    assert_eq!(near.disk(), None);
    assert_eq!(near.threshold(), AlertPercent::DEFAULT);
    let disk = |free| Some(DiskSpace { free, total: 100 });
    let no_quota = default_limits();
    assert_eq!(alert(0, no_quota, disk(21)), StorageAlert::None);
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
    assert_eq!(alert(0, no_quota, empty_disk), StorageAlert::None);
}

/// F267: the threshold set by the admins replaces 80 %, for the quota
/// and for the disk: just below it nothing, at it the alert, which
/// carries it.
#[test]
fn the_alert_follows_the_threshold() {
    let fifty = with_total(Some(1000), 50);
    assert_eq!(alert(499, fifty, None), StorageAlert::None);
    let StorageAlert::NearLimit(near) = alert(500, fifty, None) else {
        panic!("alert expected");
    };
    assert_eq!(near.threshold().get(), 50);
    let disk = |free| Some(DiskSpace { free, total: 100 });
    let ninety_five = with_total(None, 95);
    assert_eq!(alert(0, ninety_five, disk(6)), StorageAlert::None);
    assert!(matches!(
        alert(0, ninety_five, disk(5)),
        StorageAlert::NearLimit(_)
    ));
    let full = with_total(Some(1000), 100);
    assert_eq!(alert(999, full, None), StorageAlert::None);
    assert!(matches!(
        alert(1000, full, None),
        StorageAlert::NearLimit(_)
    ));
}

/// F271: a total quota of the environment accepts only its own value,
/// and is imposed on the settings that do not have it.
#[test]
fn the_environment_locks_the_total_quota() {
    let value = QuotaBytes::new(1000).unwrap();
    let locked = TotalQuota::Environment(value);
    assert_eq!(locked.source(), QuotaSource::Environment);
    assert_eq!(locked.allows(Some(value)), Ok(()));
    assert_eq!(
        locked.allows(QuotaBytes::new(999).ok()),
        Err(TotalQuotaLocked)
    );
    assert_eq!(
        locked.allows(QuotaBytes::new(1001).ok()),
        Err(TotalQuotaLocked)
    );
    assert_eq!(locked.allows(None), Err(TotalQuotaLocked));
    let stored = quotas(Some(5), Some(7));
    let imposed = locked.imposed(stored).unwrap();
    assert_eq!(imposed.total_quota_bytes, Some(value));
    assert_eq!(imposed.member_quota_bytes, stored.member_quota_bytes);
    assert_eq!(locked.imposed(imposed), None);
    let free = TotalQuota::Settings;
    assert_eq!(free.source(), QuotaSource::Settings);
    assert_eq!(free.allows(None), Ok(()));
    assert_eq!(free.imposed(stored), None);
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

/// F298: a profile picture is held to 256 KiB, just at accepted, one byte
/// more refused before any other limit; the quotas then apply as to a file.
#[test]
fn a_profile_picture_is_held_to_256_kib() {
    let avatar = |bytes, pending| Asked {
        bound: SizeBound::Avatar,
        ..asked(bytes, pending, true)
    };
    let limits = quotas(Some(1_000_000), Some(262_144));
    assert_eq!(check(avatar(262_144, 0), limits, Usage::default()), Ok(()));
    assert_eq!(
        check(
            avatar(262_145, MAX_PENDING_UPLOADS),
            limits,
            Usage::default()
        ),
        Err(LimitRefusal::AvatarTooLarge)
    );
    assert_eq!(
        ErrorCode::from(LimitRefusal::AvatarTooLarge),
        ErrorCode::AvatarTooLarge {
            max_bytes: AvatarSize::new(MAX_AVATAR_BYTES).unwrap()
        }
    );
    let used = Usage {
        server: 0,
        member: 1,
    };
    assert_eq!(
        check(avatar(262_144, 0), limits, used),
        Err(LimitRefusal::Quota(QuotaScope::Member))
    );
}

/// F502: 1 MiB accepted for a background image, one byte more refused,
/// whatever the maximum size of a file.
#[test]
fn a_background_is_bound_to_1_mib() {
    let limits = default_limits();
    let none = Usage::default();
    let background = |bytes| Asked {
        bound: SizeBound::Background,
        ..asked(bytes, 0, false)
    };
    let most = disvoice_protocol::MAX_THEME_BACKGROUND_BYTES;
    assert!(limits.max_file_bytes.get() > most + 1);
    assert_eq!(check(background(most), limits, none), Ok(()));
    let refused = check(background(most + 1), limits, none);
    assert_eq!(
        refused.map_err(ErrorCode::from),
        Err(ErrorCode::BackgroundTooLarge)
    );
}
