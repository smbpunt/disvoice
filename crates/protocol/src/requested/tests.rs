//! The list of requests follows the enumerations, and what cannot be read is
//! told as it is.

use std::collections::BTreeSet;

use super::*;
use crate::ClientMessage;
use crate::sources::variants;

/// Source of each enumeration of requests.
const SOURCES: [(&str, &str); 13] = [
    ("ClientMessage", include_str!("../messages/client.rs")),
    (
        "ConfigRequest",
        include_str!("../messages/config_requests.rs"),
    ),
    ("FileRequest", include_str!("../messages/file_requests.rs")),
    (
        "ProfileRequest",
        include_str!("../messages/profile_requests.rs"),
    ),
    (
        "DirectRequest",
        include_str!("../messages/direct_requests.rs"),
    ),
    (
        "LinkPreviewRequest",
        include_str!("../messages/link_preview.rs"),
    ),
    ("PriorityRequest", include_str!("../messages/priority.rs")),
    ("VideoRequest", include_str!("../messages/video.rs")),
    ("ThemeRequest", include_str!("../messages/theme.rs")),
    (
        "PlaybackRequest",
        include_str!("../messages/playback_requests.rs"),
    ),
    ("MemberRequest", include_str!("../messages/members.rs")),
    ("RoleRequest", include_str!("../messages/roles.rs")),
    ("SettingsRequest", include_str!("../messages/settings.rs")),
];

/// A type missing from the list would be told as unknown when it is
/// malformed.
#[test]
fn every_request_of_this_version_is_listed() {
    let mut expected = BTreeSet::new();
    let mut others = 0;
    for (name, source) in SOURCES {
        let (types, passed_on) = variants(name, source);
        expected.extend(types);
        others += passed_on;
    }
    assert_eq!(others, SOURCES.len() - 1, "one source per enumeration");
    let listed = REQUESTS.iter().map(|name| (*name).to_owned());
    assert_eq!(listed.collect::<BTreeSet<_>>(), expected);
}

/// F624: the number of the request is kept whenever it can be read, and a type
/// of another version is not mistaken for a malformed request.
#[test]
fn what_cannot_be_read_keeps_its_number() {
    use Unreadable::{Malformed, UnknownType};
    for (text, request_id, why) in [
        (
            r#"{"request_id":7,"type":"from_the_future","x":1}"#,
            Some(7),
            UnknownType,
        ),
        (r#"{"type":"from_the_future"}"#, None, UnknownType),
        (
            r#"{"request_id":4294967295,"type":"kick"}"#,
            Some(u32::MAX),
            Malformed,
        ),
        // A known request with a value of another version.
        (
            r#"{"request_id":0,"type":"set_status","status":"from_the_future"}"#,
            Some(0),
            Malformed,
        ),
        (
            r#"{"request_id":4294967296,"type":"kick"}"#,
            None,
            Malformed,
        ),
        (r#"{"request_id":-1,"type":"leave_voice"}"#, None, Malformed),
        (
            r#"{"request_id":"7","type":"leave_voice"}"#,
            None,
            Malformed,
        ),
        (r#"{"type":"leave_voice"}"#, None, Malformed),
        (r#"{"request_id":7}"#, Some(7), Malformed),
        (r#"{"request_id":7,"type":3}"#, Some(7), Malformed),
        (r#"[{"request_id":7,"type":"kick"}]"#, None, Malformed),
        (r#"{"request_id":7,"type":"kick""#, None, Malformed),
    ] {
        let expected = UnreadableFrame {
            request_id: request_id.map(RequestId),
            why,
        };
        assert_eq!(read_client_frame(text), Err(expected), "{text}");
    }
    let read = read_client_frame(r#"{"request_id":7,"type":"leave_voice","added":1}"#);
    assert_eq!(read.unwrap().message, ClientMessage::LeaveVoice);
}
