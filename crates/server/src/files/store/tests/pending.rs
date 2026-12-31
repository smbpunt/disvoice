//! Pending uploads: their end of life, and the quotas they count in (F233,
//! F259), on both storages.

use disvoice_protocol::{QuotaBytes, QuotaScope, StorageLimits};

use super::*;

fn uploads_expire_and_leave_with_their_session<S: Store>(mut store: S) {
    let alice = session(&mut store, 1);
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let first = begin_as(
        &mut store,
        (alice, Powers::member()),
        request(open, 1, false),
    )
    .unwrap();
    let late = begin(
        &mut store,
        (alice, viewer(Powers::member())),
        request(open, 1, false),
        Timestamp(1_000),
    )
    .unwrap();
    let ttl = i64::try_from(disvoice_protocol::UPLOAD_TTL_SECS * 1000).unwrap();
    let before = store
        .remove_uploads(UploadFilter::ExpiredAt(Timestamp(ttl - 1)))
        .unwrap();
    assert!(before.is_empty());
    let expired = store
        .remove_uploads(UploadFilter::ExpiredAt(Timestamp(ttl)))
        .unwrap();
    assert_eq!(expired, [first]);
    let mut of = |owner| store.remove_uploads(UploadFilter::Session(owner)).unwrap();
    assert!(of(SessionKey { serial: 2, ..alice }).is_empty());
    assert_eq!(of(alice), [late]);
    assert_eq!(store.pending_count(alice).unwrap(), 0);
}

#[test]
fn uploads_expire_and_leave_with_their_session_on_both_stores() {
    on_both(
        uploads_expire_and_leave_with_their_session,
        uploads_expire_and_leave_with_their_session,
    );
}

fn refused(result: Result<UploadId, BeginError>) -> ErrorCode {
    ErrorCode::from(result.unwrap_err())
}

fn quota(scope: QuotaScope) -> ErrorCode {
    ErrorCode::StorageQuotaReached { scope }
}

/// F259: each quota accepts an upload that fills it exactly and refuses one
/// byte more; pending uploads count; an admin has no member quota; a
/// received part is not counted twice; a thumbnail counts in the total.
fn quotas_count_pending_uploads<S: Store>(mut store: S) {
    let limits = StorageLimits {
        total_quota_bytes: QuotaBytes::new(100).ok(),
        member_quota_bytes: QuotaBytes::new(50).ok(),
        ..crate::files::default_limits()
    };
    store.set_storage_limits(limits).unwrap();
    let alice = (session(&mut store, 1), Powers::member());
    let admin = (session(&mut store, 2), Powers::admin());
    let open = channel(&mut store, ChannelAudience::Everyone, FilePolicy::Everyone);
    let first = begin_as(&mut store, alice, request(open, 30, false)).unwrap();
    assert!(begin_as(&mut store, alice, request(open, 20, false)).is_ok());
    let over = begin_as(&mut store, alice, request(open, 1, false));
    assert_eq!(refused(over), quota(QuotaScope::Member));
    // Received: its content is counted once.
    let bytes = [7_u8; 30];
    store
        .record_part(first, Part::File, (&hash_of(&bytes), 30), Signature::Other)
        .unwrap();
    assert_eq!(store.server_usage().unwrap(), 50);
    assert_eq!(store.member_usage(alice.0.user).unwrap(), 50);
    // The admin is not bound by the member quota, only by the total.
    let image = begin_as(&mut store, admin, request(open, 47, true));
    assert!(image.is_ok(), "47 bytes and a 3-byte thumbnail fill it");
    let full = begin_as(&mut store, admin, request(open, 1, false));
    assert_eq!(refused(full), quota(QuotaScope::Server));
    // The size comes before the quotas.
    let large = begin_as(
        &mut store,
        admin,
        request(open, 10 * 1024 * 1024 + 1, false),
    );
    assert!(matches!(refused(large), ErrorCode::FileTooLarge { .. }));
}

#[test]
fn quotas_count_pending_uploads_on_both_stores() {
    on_both(quotas_count_pending_uploads, quotas_count_pending_uploads);
}
