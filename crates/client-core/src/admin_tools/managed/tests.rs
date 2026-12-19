//! Matching of the cleanup reports.

use disvoice_protocol::{Id, RequestId};

use super::*;

/// A cleanup report is recognised by its target, not by its type alone.
#[test]
fn cleanup_reports_are_matched_by_target() {
    let channel = |id| CleanupTarget::ChannelMessages {
        channel_id: Id::new(id).unwrap(),
    };
    let count = CleanupCount {
        messages: 3,
        files: 0,
        bytes: 0,
    };
    let report = CleanupReport {
        request_id: RequestId(4),
        target: channel(1),
        count,
    };
    assert_eq!(cleanup_count(&report, channel(1)), Some(count));
    assert_eq!(cleanup_count(&report, channel(2)), None);
    let files = CleanupTarget::ChannelFiles {
        channel_id: Id::new(1).unwrap(),
    };
    assert_eq!(cleanup_count(&report, files), None);
}
