//! Tests of the tracks and pace of the `screen` session.

use disvoice_protocol::{MediaId, OfferedTrack};

use super::*;

mod pacing;

#[test]
fn share_audio_is_bounded_like_voice() {
    assert!(admits_audio(320));
    assert!(!admits_audio(MAX_FRAME_BYTES + 1));
}

fn offered(lines: &[(&str, TrackRole)]) -> Tracks {
    let tracks = lines.iter().map(|(mid, role)| OfferedTrack {
        mid: MediaId::new(*mid).unwrap(),
        role: *role,
    });
    Tracks::offered(&OfferedTracks::new(tracks.collect()).unwrap())
}

/// Each role is found by its line and each line by its role; those of a new
/// offer replace the previous ones: a stopped track carries nothing.
#[test]
fn tracks_are_those_of_the_last_offer() {
    let view = |index| TrackRole::View {
        slot: VideoSlot::new(index).unwrap(),
    };
    let tracks = offered(&[
        ("0", TrackRole::ShareFull),
        ("1", view(0)),
        ("2", view(1)),
        ("3", TrackRole::ShareLight),
    ]);
    assert_eq!(tracks.mid(view(1)), Some(Mid::from("2")));
    assert_eq!(tracks.role(Mid::from("3")), Some(TrackRole::ShareLight));
    assert_eq!(tracks.mid(TrackRole::ShareAudio), None);
    assert_eq!(tracks.role(Mid::from("9")), None);
    let tracks = offered(&[("1", view(0))]);
    assert_eq!(tracks.role(Mid::from("0")), None);
    assert_eq!(tracks.mid(view(1)), None);
}

/// An offer from a new session of the client is recognized by its DTLS
/// fingerprint; a renegotiation keeps its own.
#[test]
fn the_dtls_fingerprint_tells_a_new_session_from_a_renegotiation() {
    let first = "v=0\r\na=fingerprint:sha-256 AA:BB\r\nm=video 9\r\n";
    let other = "v=0\r\na=fingerprint:sha-256 CC:DD\r\n";
    assert_eq!(dtls_fingerprint(first), Some("sha-256 AA:BB"));
    assert_eq!(dtls_fingerprint(other), Some("sha-256 CC:DD"));
    assert_eq!(dtls_fingerprint("v=0\r\n"), None);
}
