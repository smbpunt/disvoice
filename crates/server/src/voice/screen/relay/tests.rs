//! Tests de la logique du relais d'écran.

use std::time::Duration;

use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn fanout(now: Instant) -> Fanout {
    let mut fanout = Fanout::new(VideoBitrate::DEFAULT);
    fanout.start(user(1), ShareAudio::WithAudio, now);
    fanout.start(user(2), ShareAudio::Silent, now);
    fanout
}

/// Image de 320 octets, à la suite de la précédente.
fn image(keyframe: bool) -> FrameInfo {
    FrameInfo {
        bytes: 320,
        keyframe,
        contiguous: true,
    }
}

fn video_at(
    fanout: &mut Fanout,
    sharer: u64,
    frame: FrameInfo,
    now: Instant,
    ready: &[u64],
) -> Vec<u64> {
    let mut targets = Vec::new();
    let ready = |viewer: UserId| ready.contains(&viewer.get());
    fanout.video_targets(user(sharer), frame, now, ready, &mut targets);
    targets.into_iter().map(UserId::get).collect()
}

fn video(fanout: &mut Fanout, sharer: u64, keyframe: bool, ready: &[u64]) -> Vec<u64> {
    video_at(fanout, sharer, image(keyframe), Instant::now(), ready)
}

fn audio(fanout: &mut Fanout, sharer: u64, ready: &[u64]) -> Vec<u64> {
    let mut targets = Vec::new();
    let ready = |viewer: UserId| ready.contains(&viewer.get());
    fanout.audio_targets(user(sharer), 320, Instant::now(), ready, &mut targets);
    targets.into_iter().map(UserId::get).collect()
}

fn due(fanout: &Fanout, now: Instant) -> Vec<u64> {
    let mut due = Vec::new();
    fanout.due_keyframe_requests(now, &mut due);
    due.into_iter().map(UserId::get).collect()
}

/// Seule la session assise dans le vocal, qui partage ou regarde, ouvre
/// sa session `screen`.
#[test]
fn only_the_seated_session_in_use_may_open() {
    assert_eq!(may_open(Some(4), 4, true), Ok(()));
    let refused = Err(ErrorCode::InvalidState);
    assert_eq!(may_open(Some(4), 4, false), refused);
    assert_eq!(may_open(Some(4), 5, true), refused);
    assert_eq!(may_open(None, 4, true), refused);
}

/// F122 : le son d'un partage annoncé sans son n'est pas relayé.
#[test]
fn a_silent_share_relays_no_sound() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(4), user(2), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    assert_eq!(video(&mut fanout, 2, true, &[4]), [4]);
    assert_eq!(audio(&mut fanout, 1, &[3]), [3]);
    assert!(audio(&mut fanout, 2, &[4]).is_empty());
}

/// F120 : rien n'est relayé à qui ne regarde pas, ni avant que sa
/// session soit prête ; il commence par une image clé, le son suit.
#[test]
fn spectators_start_with_a_keyframe_then_get_the_sound() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    assert!(video(&mut fanout, 1, true, &[3, 4]).is_empty(), "personne");
    fanout.watch(user(3), user(1), false);
    assert!(video(&mut fanout, 1, true, &[]).is_empty(), "pas prêt");
    assert!(video(&mut fanout, 1, false, &[3]).is_empty(), "image clé");
    assert!(
        audio(&mut fanout, 1, &[3]).is_empty(),
        "son après l'image clé"
    );
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    assert_eq!(video(&mut fanout, 1, false, &[3]), [3]);
    assert_eq!(audio(&mut fanout, 1, &[3]), [3]);
    assert!(
        video(&mut fanout, 2, true, &[3]).is_empty(),
        "autre partage"
    );
}

/// F120 : une image clé est demandée quand le spectateur est prêt, au
/// plus une fois par 500 ms, et pas de nouveau quand elle est arrivée.
#[test]
fn keyframes_are_requested_for_ready_spectators() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), false);
    assert!(due(&fanout, now).is_empty(), "session pas prête");
    fanout.viewer_ready(user(3));
    assert_eq!(due(&fanout, now), [1]);
    fanout.keyframe_requested(user(1), now);
    // Deuxième spectateur déjà prêt : demande retenue 500 ms.
    fanout.watch(user(4), user(1), true);
    assert!(due(&fanout, now + Duration::from_millis(100)).is_empty());
    assert_eq!(
        fanout.next_deadline(now + Duration::from_millis(100)),
        Some(now + Duration::from_millis(500))
    );
    // L'image clé de la première demande sert les deux.
    assert_eq!(video(&mut fanout, 1, true, &[3, 4]), [3, 4]);
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
    // Un spectateur prêt qui attend encore (image clé perdue) : chaque
    // image redemande, au rythme du limiteur.
    fanout.watch(user(5), user(1), false);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
    assert_eq!(video(&mut fanout, 1, false, &[3, 4, 5]), [3, 4]);
    assert_eq!(due(&fanout, now + Duration::from_secs(1)), [1]);
    fanout.keyframe_requested(user(1), now + Duration::from_secs(1));
    assert_eq!(video(&mut fanout, 1, true, &[3, 4, 5]), [3, 4, 5]);
    assert!(due(&fanout, now + Duration::from_secs(2)).is_empty());
    // Un PLI redemande.
    fanout.viewer_wants_keyframe(user(4));
    assert_eq!(due(&fanout, now + Duration::from_secs(2)), [1]);
}

/// Un partageur qui ne peut pas recevoir la demande (session perdue) : la
/// demande est abandonnée, il ne reste ni demande due ni échéance passée.
/// Sa prochaine image non clé la refait.
#[test]
fn an_undeliverable_request_does_not_stay_due() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.keyframe_requested(user(1), now);
    fanout.viewer_wants_keyframe(user(3));
    let late = now + Duration::from_secs(5);
    assert_eq!(due(&fanout, late), [1]);
    assert_eq!(fanout.next_deadline(late), None, "pas d'échéance passée");
    fanout.keyframe_undeliverable(user(1));
    assert!(due(&fanout, late).is_empty());
    assert_eq!(fanout.next_deadline(late), None);
    // Le spectateur attend toujours : la prochaine image la redemande.
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert_eq!(due(&fanout, late), [1]);
}

/// Une session devenue prête (renégociation qui ajoute la piste, ou
/// session rouverte après une perte d'ICE) repart d'une image clé, même
/// si elle en avait déjà reçu une.
#[test]
fn a_session_ready_again_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.keyframe_requested(user(1), now);
    fanout.viewer_ready(user(3));
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert!(audio(&mut fanout, 1, &[3]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    // Qui ne regarde rien n'attend rien.
    fanout.viewer_ready(user(9));
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
}

/// Un trou dans ce qu'envoie le partageur : tous ses spectateurs repartent
/// d'une image clé, demandée aussitôt.
#[test]
fn a_gap_from_the_sharer_waits_for_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(4), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3, 4]), [3, 4]);
    fanout.keyframe_requested(user(1), now);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
    let gap = FrameInfo {
        contiguous: false,
        ..image(false)
    };
    assert!(video_at(&mut fanout, 1, gap, now, &[3, 4]).is_empty());
    assert!(video(&mut fanout, 1, false, &[3, 4]).is_empty());
    assert!(audio(&mut fanout, 1, &[3, 4]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    // Une image clé après un trou se décode : elle passe.
    let keyframe_after_gap = FrameInfo {
        contiguous: false,
        ..image(true)
    };
    let back = video_at(&mut fanout, 1, keyframe_after_gap, now, &[3, 4]);
    assert_eq!(back, [3, 4]);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
}

/// F125 : une image refusée par le plafond est un trou ; les spectateurs
/// repartent de l'image clé suivante, qui trouve place dans le plafond
/// parce que les images que personne ne peut recevoir ne l'usent pas.
#[test]
fn an_image_over_the_cap_waits_for_the_next_keyframe() {
    let now = Instant::now();
    let mut fanout = Fanout::new(VideoBitrate::from_kbps(1000).unwrap());
    fanout.start(user(1), ShareAudio::Silent, now);
    fanout.watch(user(3), user(1), true);
    let frame = |bytes, keyframe| FrameInfo {
        bytes,
        keyframe,
        contiguous: true,
    };
    assert_eq!(
        video_at(&mut fanout, 1, frame(100_000, true), now, &[3]),
        [3]
    );
    fanout.keyframe_requested(user(1), now);
    let refused = video_at(&mut fanout, 1, frame(30_000, false), now, &[3]);
    assert!(refused.is_empty(), "au-delà d'une seconde de plafond");
    // La suivante tiendrait, mais le spectateur attend une image clé.
    let after = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, frame(10_000, false), after, &[3]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    // Les images ignorées n'ont rien coûté : l'image clé passe dès que la
    // dette de la première le permet.
    let later = now + Duration::from_millis(650);
    let keyframe = video_at(&mut fanout, 1, frame(100_000, true), later, &[3]);
    assert_eq!(keyframe, [3]);
}

/// Bascule d'un partage à l'autre : on repart d'une image clé du
/// nouveau, sans rien recevoir de l'ancien.
#[test]
fn switching_shares_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.watch(user(3), user(2), true);
    assert_eq!(due(&fanout, now), [2]);
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert!(video(&mut fanout, 2, false, &[3]).is_empty());
    assert_eq!(video(&mut fanout, 2, true, &[3]), [3]);
    fanout.unwatch(user(3));
    assert!(video(&mut fanout, 2, true, &[3]).is_empty());
    assert!(!fanout.has_use(user(3)));
}

/// F124 : un partage arrêté n'a plus de spectateurs ; quitter le vocal
/// arrête son partage et ce qu'on regardait.
#[test]
fn stopped_shares_and_departures_release_everyone() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(1), user(2), true);
    assert!(fanout.has_use(user(3)));
    fanout.left(user(1));
    assert!(!fanout.has_use(user(3)), "son partage s'est arrêté");
    assert!(!fanout.has_use(user(1)));
    assert!(
        video(&mut fanout, 1, true, &[3]).is_empty(),
        "plus de partage"
    );
    assert!(video(&mut fanout, 2, true, &[1]).is_empty());
    fanout.stop(user(2));
    assert!(!fanout.has_use(user(2)));
}

/// F125 : le plafond s'applique à chaque partage, et change à chaud.
#[test]
fn the_cap_holds_each_share_and_changes_live() {
    let now = Instant::now();
    let mut fanout = Fanout::new(VideoBitrate::from_kbps(1000).unwrap());
    fanout.start(user(1), ShareAudio::Silent, now);
    fanout.watch(user(3), user(1), true);
    let keyframe = |bytes| FrameInfo {
        bytes,
        keyframe: true,
        contiguous: true,
    };
    // 125 000 octets par seconde, une seconde de rafale : une image qui la
    // remplit passe, la suivante non.
    assert_eq!(video_at(&mut fanout, 1, keyframe(125_000), now, &[3]), [3]);
    let soon = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, keyframe(2_000), soon, &[3]).is_empty());
    fanout.set_cap(VideoBitrate::from_kbps(8000).unwrap(), soon);
    assert_eq!(video_at(&mut fanout, 1, keyframe(900_000), soon, &[3]), [3]);
}

/// Session du partageur rouverte (perte d'ICE) : son flux repart de zéro,
/// ses spectateurs attendent une image clé ; un partage sans spectateur
/// ne demande rien.
#[test]
fn a_reopened_sharer_session_restarts_its_viewers() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.sharer_ready(user(2));
    assert!(due(&fanout, now).is_empty(), "personne ne regarde");
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.sharer_ready(user(1));
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert_eq!(due(&fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
}
