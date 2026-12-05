//! Ce que les alertes retiennent ou oublient (F134, F135) : rôle annoncé
//! sans changement, mes propres départs, bandeau « déplacé » en attente.

use disvoice_protocol::{Role, ServerMessage, VoiceLeaveReason};

use super::alerts::{A, JEUX, cues, in_salon, notice, role, voice_left};
use super::{Harness, ME, SALON, channel};
use crate::app::intent::Intent;
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

/// Le serveur annonce aussi un rôle inchangé : ni son ni bandeau ; un
/// vrai changement reste annoncé.
#[test]
fn a_role_announced_again_raises_nothing() {
    let mut harness = in_salon(Role::Admin);
    assert!(cues(&harness.message(A, role(ME, Role::Admin))).is_empty());
    assert_eq!(notice(&harness), None);

    let commands = harness.message(A, role(ME, Role::Member));
    assert!(!cues(&commands).is_empty());
    assert!(cues(&harness.message(A, role(ME, Role::Member))).is_empty());
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a retiré le rôle admin")
    );
}

/// Mes propres départs annoncés par le serveur, hors « sorti » et canal
/// devenu réservé : ni son ni bandeau (mon départ volontaire a déjà
/// sonné ; expulsion, bannissement et déplacement sonnent ailleurs).
#[test]
fn my_own_departures_raise_nothing() {
    let reasons = [
        VoiceLeaveReason::Left,
        VoiceLeaveReason::Disconnected,
        VoiceLeaveReason::Deleted,
        VoiceLeaveReason::Moved,
        VoiceLeaveReason::Kicked,
        VoiceLeaveReason::Banned,
    ];
    for reason in reasons {
        let mut harness = in_salon(Role::Member);
        harness.states.voice = None;
        let commands = harness.message(A, voice_left(ME, SALON, reason));
        assert!(cues(&commands).is_empty(), "{reason:?}");
        assert_eq!(notice(&harness), None, "{reason:?}");
    }
}

/// Déplacé dans un canal encore inconnu : le bandeau attend.
fn moved_unseen() -> Harness {
    let mut harness = in_salon(Role::Member);
    harness.states.voice = Some((A, channel(JEUX)));
    harness.message(
        A,
        ServerMessage::VoiceMoved {
            channel_id: channel(JEUX),
        },
    );
    assert!(harness.model.alerts.pending_move.is_some());
    harness
}

/// Le bandeau « déplacé » en attente est oublié quand je quitte le vocal
/// de ce serveur, quand la connexion s'arrête et quand le serveur est
/// retiré : il ne sort pas plus tard.
#[test]
fn a_pending_move_banner_is_forgotten() {
    let mut harness = moved_unseen();
    harness.states.voice = None;
    harness.message(A, voice_left(ME, JEUX, VoiceLeaveReason::Left));
    assert!(harness.model.alerts.pending_move.is_none());

    let mut harness = moved_unseen();
    let stop = ConnectionStatus::Stopped(StopReason::SessionReplaced);
    harness.event(A, ServerEventKind::Status(stop));
    assert!(harness.model.alerts.pending_move.is_none());

    let mut harness = moved_unseen();
    harness.intent(Intent::RemoveServer(A));
    harness.intent(Intent::ConfirmRemoveServer);
    assert!(harness.model.alerts.pending_move.is_none());
}
