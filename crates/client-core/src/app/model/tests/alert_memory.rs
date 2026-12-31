//! What the alerts keep or forget (F134, F135): role announced
//! without change, my own departures, pending "moved" banner.

use crate::state::Role;
use disvoice_protocol::{ServerMessage, VoiceLeaveReason};

use super::alerts::{A, JEUX, cues, in_salon, notice, role, voice_left};
use super::{Harness, ME, SALON, channel};
use crate::app::intent::Intent;
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

/// The server also announces an unchanged role: neither sound nor banner; a
/// real change is still announced.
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

/// My own departures announced by the server, outside "removed" and channel
/// made reserved: neither sound nor banner (my voluntary departure has already
/// rung; kick, ban and move ring elsewhere).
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

/// Moved to a still-unknown channel: the banner waits.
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

/// The pending "moved" banner is forgotten when I leave the voice
/// of this server, when the connection stops and when the server is
/// removed: it does not come out later.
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
