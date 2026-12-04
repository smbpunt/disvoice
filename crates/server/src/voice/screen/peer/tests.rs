//! Tests des pistes et de la cadence de la session `screen`.

use super::*;

#[test]
fn share_audio_is_bounded_like_voice() {
    assert!(admits_audio(320));
    assert!(!admits_audio(MAX_FRAME_BYTES + 1));
}

#[test]
fn first_track_of_each_kind_and_direction_is_kept() {
    let mut tracks = Tracks::default();
    tracks.added(MediaKind::Video, Direction::RecvOnly, Mid::from("0"));
    tracks.added(MediaKind::Video, Direction::RecvOnly, Mid::from("9"));
    tracks.added(MediaKind::Audio, Direction::SendOnly, Mid::from("3"));
    tracks.added(MediaKind::Audio, Direction::SendRecv, Mid::from("4"));
    assert_eq!(tracks.video_in(), Some(Mid::from("0")));
    assert_eq!(tracks.audio_out(), Some(Mid::from("3")));
    assert_eq!(tracks.audio_in(), None);
    assert_eq!(tracks.video_out(), None);
}

/// Une renégociation qui change le sens d'une piste est suivie : une
/// piste arrêtée (`inactive`) ne reçoit plus rien, une piste ajoutée
/// inactive puis activée sert ensuite.
#[test]
fn tracks_follow_direction_changes() {
    let mut tracks = Tracks::default();
    tracks.added(MediaKind::Video, Direction::SendOnly, Mid::from("0"));
    tracks.added(MediaKind::Video, Direction::Inactive, Mid::from("1"));
    assert_eq!(tracks.video_out(), Some(Mid::from("0")));
    tracks.changed(Mid::from("0"), Direction::Inactive);
    assert_eq!(tracks.video_out(), None);
    tracks.changed(Mid::from("1"), Direction::SendOnly);
    assert_eq!(tracks.video_out(), Some(Mid::from("1")));
    tracks.changed(Mid::from("7"), Direction::RecvOnly);
    assert_eq!(tracks.video_in(), None, "piste inconnue ignorée");
}

/// « Prête » n'est signalé qu'au passage : à la connexion avec la piste,
/// ou à l'ajout de la piste sur une session déjà établie.
#[test]
fn readiness_is_signalled_once_when_it_starts() {
    let mut tracks = Tracks::default();
    tracks.added(MediaKind::Video, Direction::SendOnly, Mid::from("0"));
    let mut events = Vec::new();
    let before = Readiness::of(false, &tracks);
    before.push_changes(Readiness::of(true, &tracks), &mut events);
    assert!(matches!(events[..], [PeerEvent::VideoReady]));
    // Le partageur ajoute sa piste d'envoi par renégociation.
    events.clear();
    let before = Readiness::of(true, &tracks);
    tracks.added(MediaKind::Video, Direction::RecvOnly, Mid::from("1"));
    before.push_changes(Readiness::of(true, &tracks), &mut events);
    assert!(matches!(events[..], [PeerEvent::SharerReady]));
    events.clear();
    let same = Readiness::of(true, &tracks);
    same.push_changes(same, &mut events);
    assert!(events.is_empty());
}

#[test]
fn tracks_are_bounded() {
    let mut tracks = Tracks::default();
    for index in 0..10 {
        tracks.added(
            MediaKind::Audio,
            Direction::Inactive,
            Mid::from(&*index.to_string()),
        );
    }
    tracks.added(MediaKind::Video, Direction::SendOnly, Mid::from("v"));
    assert_eq!(tracks.lines.len(), MAX_TRACKS);
    assert_eq!(tracks.video_out(), None);
}

/// Une offre d'une nouvelle session du client se reconnaît à son empreinte
/// DTLS ; une renégociation garde la sienne.
#[test]
fn the_dtls_fingerprint_tells_a_new_session_from_a_renegotiation() {
    let first = "v=0\r\na=fingerprint:sha-256 AA:BB\r\nm=video 9\r\n";
    let other = "v=0\r\na=fingerprint:sha-256 CC:DD\r\n";
    assert_eq!(dtls_fingerprint(first), Some("sha-256 AA:BB"));
    assert_eq!(dtls_fingerprint(other), Some("sha-256 CC:DD"));
    assert_eq!(dtls_fingerprint("v=0\r\n"), None);
}
