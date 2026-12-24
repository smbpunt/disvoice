//! Tests of the negotiation of the tracks.

use super::*;

const SHARE: TrackGroup = TrackGroup::Sent(VideoKind::Share);
const WEBCAM: TrackGroup = TrackGroup::Sent(VideoKind::Webcam);
const WATCH: TrackGroup = TrackGroup::Received(VideoSlot::FIRST);

const VIEW: [TrackRole; 2] = [
    TrackRole::View {
        slot: VideoSlot::FIRST,
    },
    TrackRole::ViewAudio {
        slot: VideoSlot::FIRST,
    },
];

const SENT: [TrackRole; 3] = [
    TrackRole::ShareFull,
    TrackRole::ShareLight,
    TrackRole::ShareAudio,
];

fn mid(name: &str) -> Mid {
    Mid::from(name)
}

/// Offers the roles returned by `want`, their lines numbered from `first`;
/// returns those roles.
fn offer(negotiation: &mut Negotiation, group: TrackGroup, first: u8) -> Vec<TrackRole> {
    let roles = negotiation.want(&[group]);
    let added: Vec<_> = roles
        .iter()
        .zip(first..)
        .map(|(role, index)| (mid(&index.to_string()), *role))
        .collect();
    if !added.is_empty() {
        negotiation.offered(&added);
    }
    roles
}

/// F468: both versions and the sound of a share are opened at once, so that
/// changing version, source or sound never renegotiates; the same for the
/// two versions of a webcam.
#[test]
fn a_group_opens_all_its_tracks_at_once() {
    let mut negotiation = Negotiation::default();
    assert_eq!(offer(&mut negotiation, SHARE, 0), SENT);
    negotiation.answered();
    assert_eq!(offer(&mut negotiation, SHARE, 3), [], "nothing missing");
    let webcam = [TrackRole::WebcamFull, TrackRole::WebcamLight];
    assert_eq!(offer(&mut negotiation, WEBCAM, 3), webcam);
    negotiation.answered();
    // The sharer starts watching: only the receiving tracks.
    assert_eq!(offer(&mut negotiation, WATCH, 5), VIEW);
    negotiation.answered();
    let lines = negotiation.lines();
    assert_eq!(lines.mid(TrackRole::ShareLight), Some(mid("1")));
    assert_eq!(lines.role(mid("4")), Some(TrackRole::WebcamLight));
    assert_eq!(lines.role(mid("9")), None);
    // A webcam slot has no sound; a group asked for twice is offered once.
    let slot = VideoSlot::new(3).unwrap();
    let camera = TrackGroup::Received(slot);
    assert_eq!(
        negotiation.want(&[camera, camera]),
        [TrackRole::View { slot }]
    );
}

/// The kind and the direction of a line are those the server demands of its
/// role.
#[test]
fn each_role_has_its_kind_and_direction() {
    let of = |group: TrackGroup| group.roles().into_iter().map(line).collect::<Vec<_>>();
    let sent = (MediaKind::Video, Direction::SendOnly);
    assert_eq!(
        of(SHARE),
        [sent, sent, (MediaKind::Audio, Direction::SendOnly)]
    );
    assert_eq!(of(WEBCAM), [sent, sent]);
    assert_eq!(
        of(WATCH),
        [
            (MediaKind::Video, Direction::RecvOnly),
            (MediaKind::Audio, Direction::RecvOnly)
        ]
    );
}

#[test]
fn a_track_wanted_while_an_offer_waits_leaves_with_the_next_one() {
    let mut negotiation = Negotiation::default();
    assert_eq!(offer(&mut negotiation, WATCH, 0), VIEW);
    // The share requested during the wait does not go out yet.
    assert_eq!(offer(&mut negotiation, SHARE, 2), []);
    assert_eq!(negotiation.lines(), &Lines::default(), "nothing answered");
    // The answer returns it: it goes out in the next offer.
    assert_eq!(negotiation.answered(), [SHARE]);
    assert_eq!(negotiation.lines().mid(VIEW[0]), Some(mid("0")));
    assert_eq!(offer(&mut negotiation, SHARE, 2), SENT);
    // No outgoing video before the answer.
    assert_eq!(negotiation.lines().mid(TrackRole::ShareFull), None);
    assert_eq!(negotiation.answered(), []);
    let sent = negotiation.lines().mid(TrackRole::ShareFull);
    assert_eq!(sent, Some(mid("2")));
}

/// Lines of the pending offer and their roles.
fn roles(negotiation: &Negotiation) -> Vec<(String, TrackRole)> {
    let tracks = negotiation.offered_tracks().unwrap();
    let roles = tracks.into_iter();
    roles
        .map(|track| (track.mid.as_str().to_owned(), track.role))
        .collect()
}

#[test]
fn an_offer_gives_the_role_of_its_new_and_old_lines() {
    let mut negotiation = Negotiation::default();
    offer(&mut negotiation, WATCH, 0);
    let received = [("0".to_owned(), VIEW[0]), ("1".to_owned(), VIEW[1])];
    assert_eq!(roles(&negotiation), received);
    negotiation.answered();
    offer(&mut negotiation, SHARE, 2);
    let mut all = received.to_vec();
    all.extend([
        ("2".to_owned(), TrackRole::ShareFull),
        ("3".to_owned(), TrackRole::ShareLight),
        ("4".to_owned(), TrackRole::ShareAudio),
    ]);
    assert_eq!(roles(&negotiation), all);
    // Refused, its lines are in no later offer.
    negotiation.refused();
    assert_eq!(roles(&negotiation), received);
}

#[test]
fn a_refused_offer_does_not_block_the_next_one() {
    let mut negotiation = Negotiation::default();
    offer(&mut negotiation, WATCH, 0);
    // Refused (the watched share stopped before the offer): nothing
    // is negotiated, nothing waits any more, nothing is wanted by itself.
    assert_eq!(negotiation.refused(), []);
    assert_eq!(negotiation, Negotiation::default());
    // A new viewing starts again from an offer.
    assert_eq!(offer(&mut negotiation, WATCH, 2), VIEW);
    negotiation.answered();
    assert_eq!(negotiation.lines().mid(VIEW[0]), Some(mid("2")));
}

#[test]
fn a_refusal_keeps_what_was_negotiated_and_what_was_wanted_since() {
    let mut negotiation = Negotiation::default();
    offer(&mut negotiation, SHARE, 0);
    negotiation.answered();
    // The sharer starts watching; during the wait, they turn on their webcam.
    assert_eq!(offer(&mut negotiation, WATCH, 3), VIEW);
    assert_eq!(offer(&mut negotiation, WEBCAM, 5), []);
    let queued = negotiation.refused();
    assert_eq!(queued, [WEBCAM]);
    let lines = negotiation.lines();
    assert_eq!(lines.mid(TrackRole::ShareFull), Some(mid("0")));
    assert_eq!(lines.mid(VIEW[0]), None);
    // Only the webcam goes out again; watching will be asked for separately.
    assert_eq!(
        negotiation.want(&queued),
        [TrackRole::WebcamFull, TrackRole::WebcamLight]
    );
}
