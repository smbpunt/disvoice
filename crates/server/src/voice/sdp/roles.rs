//! Agreement between the lines of a `screen` offer and the roles its
//! client gives them: pure logic, on the read sections.

use disvoice_protocol::{OfferedTrack, TrackRole, VideoSlot};

use super::Section;

/// Does each active line have exactly one role, which goes with its kind and
/// its direction? A stopped line has none.
pub(super) fn roles_allowed(sections: &[Section<'_>], tracks: &[OfferedTrack]) -> bool {
    let active: Vec<&Section<'_>> = sections
        .iter()
        .filter(|section| section.direction() != "inactive")
        .collect();
    active.len() == tracks.len()
        && tracks.iter().enumerate().all(|(index, track)| {
            let repeated = tracks[..index]
                .iter()
                .any(|other| other.mid == track.mid || other.role == track.role);
            let mut lines = active
                .iter()
                .filter(|section| section.mid() == Some(track.mid.as_str()));
            match (lines.next(), lines.next()) {
                (Some(line), None) => {
                    !repeated && shape(track.role) == Some((line.kind, line.direction()))
                }
                (Some(_), Some(_)) | (None, _) => false,
            }
        })
}

/// Kind and direction, seen from the client, of the line that carries this
/// role; `None` for a role not served yet: only the full version of a share
/// and the first reception slot are.
fn shape(role: TrackRole) -> Option<(&'static str, &'static str)> {
    match role {
        TrackRole::ShareFull => Some(("video", "sendonly")),
        TrackRole::ShareAudio => Some(("audio", "sendonly")),
        TrackRole::View { slot } => (slot == VideoSlot::FIRST).then_some(("video", "recvonly")),
        TrackRole::ViewAudio { slot } => {
            (slot == VideoSlot::FIRST).then_some(("audio", "recvonly"))
        }
        TrackRole::ShareLight | TrackRole::WebcamFull | TrackRole::WebcamLight => None,
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::MediaId;

    use super::super::sections;
    use super::*;

    const SHARE: TrackRole = TrackRole::ShareFull;
    const SHARE_AUDIO: TrackRole = TrackRole::ShareAudio;

    fn slot(index: u64) -> VideoSlot {
        VideoSlot::new(index).unwrap()
    }

    /// Are these roles accepted on these lines (`"<kind> <direction> <mid>"`)?
    fn allowed(lines: &[&str], tracks: &[(&str, TrackRole)]) -> bool {
        let sdp: String = lines
            .iter()
            .map(|line| {
                let words: Vec<&str> = line.split(' ').collect();
                let (kind, direction, mid) = (words[0], words[1], words[2]);
                format!("m={kind} 9 UDP/TLS/RTP/SAVPF 108\r\na=mid:{mid}\r\na={direction}\r\n")
            })
            .collect();
        let tracks: Vec<OfferedTrack> = tracks
            .iter()
            .map(|(mid, role)| OfferedTrack {
                mid: MediaId::new(*mid).unwrap(),
                role: *role,
            })
            .collect();
        roles_allowed(&sections(&sdp), &tracks)
    }

    #[test]
    fn each_role_goes_on_its_line() {
        let lines = [
            "video sendonly 0",
            "audio sendonly 1",
            "video recvonly 2",
            "audio recvonly 3",
        ];
        let first = VideoSlot::FIRST;
        let roles = [
            ("0", SHARE),
            ("1", SHARE_AUDIO),
            ("2", TrackRole::View { slot: first }),
            ("3", TrackRole::ViewAudio { slot: first }),
        ];
        assert!(allowed(&lines, &roles));
        let reversed: Vec<_> = roles.iter().rev().copied().collect();
        assert!(allowed(&lines, &reversed), "the order does not matter");
        // Every other role on each line is refused.
        for (index, (mid, own)) in roles.iter().enumerate() {
            for (_, other) in &roles {
                let accepted = allowed(&lines[index..=index], &[(mid, *other)]);
                assert_eq!(accepted, own == other, "{other:?} on {}", lines[index]);
            }
        }
        assert!(!allowed(&["video sendrecv 0"], &[("0", SHARE)]));
    }

    #[test]
    fn each_active_line_has_one_role() {
        let lines = ["video sendonly 0", "audio sendonly 1"];
        assert!(!allowed(&lines, &[]), "no role at all");
        assert!(!allowed(&lines, &[("0", SHARE)]), "a line without a role");
        let unknown = [("0", SHARE), ("7", SHARE_AUDIO)];
        assert!(!allowed(&lines, &unknown), "a role without a line");
        let twice = [("0", SHARE), ("0", SHARE)];
        assert!(!allowed(&lines, &twice), "two roles on a line");
        let videos = ["video sendonly 0", "video sendonly 1"];
        let same = [("0", SHARE), ("1", SHARE)];
        assert!(!allowed(&videos, &same), "a role on two lines");
        let homonyms = ["video sendonly 0", "video sendonly 0"];
        assert!(!allowed(&homonyms, &same), "two lines of the same name");
    }

    #[test]
    fn a_stopped_line_has_no_role() {
        let lines = ["video inactive 0", "video sendonly 1"];
        assert!(allowed(&lines, &[("1", SHARE)]));
        assert!(!allowed(&lines, &[("0", SHARE)]));
        let both = [("0", SHARE_AUDIO), ("1", SHARE)];
        assert!(!allowed(&lines, &both));
        assert!(allowed(&lines[..1], &[]));
    }

    /// F468 and F461 come with the tasks that relay them.
    #[test]
    fn roles_not_served_yet_are_refused() {
        for role in [
            TrackRole::ShareLight,
            TrackRole::WebcamFull,
            TrackRole::WebcamLight,
        ] {
            assert!(!allowed(&["video sendonly 0"], &[("0", role)]), "{role:?}");
        }
        let view = TrackRole::View { slot: slot(1) };
        assert!(!allowed(&["video recvonly 0"], &[("0", view)]));
        let audio = TrackRole::ViewAudio { slot: slot(1) };
        assert!(!allowed(&["audio recvonly 0"], &[("0", audio)]));
    }
}
