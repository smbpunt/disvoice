//! Sound alerts (F135 to F138): one test per row of the table of § 3 of
//! `docs/v1.3/spec.md`, target and witness; nothing outside my voice channel, except what
//! targets me; my toggles; "Interface sounds" unticked and headset
//! muted.

use disvoice_protocol::{
    ChannelAudience, Role, ServerMessage, ServerMute, ShareStopReason, VoiceJoinReason,
    VoiceLeaveReason,
};

use super::alerts::{
    A, JEUX, cues, in_salon, notice, share_of, voice_joined, voice_left, with_voice_channel,
};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::intent::Intent;
use crate::audio::{CueKind, MuteState};
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

/// Carol, third user.
const CAROL: u64 = 3;

/// In the room with Bob (already there); "jeux" exists next to it.
fn witness() -> Harness {
    let mut harness = in_salon(Role::Member);
    with_voice_channel(&mut harness, ChannelAudience::Everyone);
    harness
}

/// Sound heard by the witness for this message, without a banner.
fn heard(harness: &mut Harness, message: ServerMessage) -> Vec<CueKind> {
    let commands = harness.message(A, message);
    assert_eq!(notice(harness), None, "nothing displayed for a witness");
    cues(&commands)
}

fn mute(who: u64, state: ServerMute) -> ServerMessage {
    ServerMessage::ServerMuteChanged {
        user_id: user(who),
        state,
    }
}

fn share_stopped(who: u64, channel_id: u64, reason: ShareStopReason) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id: user(who),
        channel_id: channel(channel_id),
        reason,
    }
}

/// Arrival of a participant: "Arrival" for the witness.
#[test]
fn row_arrival() {
    let mut harness = witness();
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Joined);
    assert_eq!(heard(&mut harness, joined), [CueKind::Joined]);
}

/// Voluntary departure, connection loss, channel made reserved (and channel
/// deleted): "Departure" for the witness.
#[test]
fn row_departure() {
    for reason in [
        VoiceLeaveReason::Left,
        VoiceLeaveReason::Disconnected,
        VoiceLeaveReason::Restricted,
        VoiceLeaveReason::Deleted,
    ] {
        let mut harness = witness();
        let left = voice_left(BOB, SALON, reason);
        assert_eq!(heard(&mut harness, left), [CueKind::Left], "{reason:?}");
    }
}

/// Moved by an admin into my channel: same sound for the target (see
/// `row_moved_by_an_admin`) and the witness.
#[test]
fn row_moved_into_my_channel() {
    let mut harness = witness();
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Moved);
    assert_eq!(heard(&mut harness, joined), [CueKind::MovedIn]);
}

/// Moved by an admin out of my channel: "Moved (departure)", not
/// "Departure"; nothing for the arrival in the other channel.
#[test]
fn row_moved_out_of_my_channel() {
    let mut harness = witness();
    let left = voice_left(BOB, SALON, VoiceLeaveReason::Moved);
    assert_eq!(heard(&mut harness, left), [CueKind::MovedOut]);
    let joined = voice_joined(BOB, JEUX, VoiceJoinReason::Moved);
    assert!(heard(&mut harness, joined).is_empty());
}

/// Microphone cut, then restored, by an admin: same sound as the target
/// (`row_mic_muted_and_restored_by_an_admin`).
#[test]
fn row_mic_muted_and_restored_witnessed() {
    let mut harness = witness();
    assert_eq!(
        heard(&mut harness, mute(BOB, ServerMute::Muted)),
        [CueKind::AdminMuted]
    );
    assert_eq!(
        heard(&mut harness, mute(BOB, ServerMute::Unmuted)),
        [CueKind::AdminUnmuted]
    );
}

/// Removed from voice, kicked, banned: same sound as the target.
#[test]
fn rows_removed_kicked_banned_witnessed() {
    for (reason, cue) in [
        (VoiceLeaveReason::Removed, CueKind::Removed),
        (VoiceLeaveReason::Kicked, CueKind::Kicked),
        (VoiceLeaveReason::Banned, CueKind::Banned),
    ] {
        let mut harness = witness();
        let left = voice_left(BOB, SALON, reason);
        assert_eq!(heard(&mut harness, left), [cue], "{reason:?}");
    }
}

/// Kicked, banned: the target hears them at the end of its session, not at its
/// exit from voice that precedes it (a single sound).
#[test]
fn rows_kicked_banned_target_sound_once() {
    for (leave, stop, cue) in [
        (
            VoiceLeaveReason::Kicked,
            StopReason::Kicked,
            CueKind::Kicked,
        ),
        (
            VoiceLeaveReason::Banned,
            StopReason::Banned(disvoice_protocol::BanExpiry::Permanent),
            CueKind::Banned,
        ),
    ] {
        let mut harness = witness();
        harness.states.voice = None;
        assert!(cues(&harness.message(A, voice_left(ME, SALON, leave))).is_empty());
        let status = ServerEventKind::Status(ConnectionStatus::Stopped(stop));
        assert_eq!(cues(&harness.event(A, status)), [cue]);
    }
}

/// Share started: "Share started" for the witness, nothing for the
/// sharer.
#[test]
fn row_share_started() {
    let mut harness = witness();
    let started = |who| ServerMessage::ShareStarted {
        share: share_of(who, SALON),
    };
    assert_eq!(heard(&mut harness, started(BOB)), [CueKind::ShareStarted]);
    assert!(heard(&mut harness, started(ME)).is_empty());
}

/// Share stopped by an admin: same sound as the target; a stop by the
/// sharer does not ring.
#[test]
fn row_share_stopped_by_an_admin_witnessed() {
    let mut harness = witness();
    let by_admin = share_stopped(BOB, SALON, ShareStopReason::StoppedByAdmin);
    assert_eq!(heard(&mut harness, by_admin), [CueKind::ShareInterrupted]);
    for reason in [
        ShareStopReason::Stopped,
        ShareStopReason::LeftVoice,
        ShareStopReason::NotAllowed,
    ] {
        assert!(heard(&mut harness, share_stopped(BOB, SALON, reason)).is_empty());
    }
}

/// F555: a shared window that closed: same sound for its sharer and for who is
/// in the channel, nothing elsewhere.
#[test]
fn row_shared_window_closed() {
    let mut harness = witness();
    for who in [BOB, ME] {
        let closed = share_stopped(who, SALON, ShareStopReason::SourceClosed);
        assert_eq!(heard(&mut harness, closed), [CueKind::ShareInterrupted]);
    }
    let elsewhere = share_stopped(CAROL, JEUX, ShareStopReason::SourceClosed);
    assert!(heard(&mut harness, elsewhere).is_empty());
}

/// Named admin, admin role removed: nothing for the witness.
#[test]
fn rows_promoted_demoted_not_witnessed() {
    let mut harness = witness();
    for role in [Role::Admin, Role::Member] {
        let changed = ServerMessage::RoleChanged {
            user_id: user(BOB),
            role,
        };
        assert!(heard(&mut harness, changed).is_empty());
    }
}

/// Nothing outside my voice channel: another channel of the server, or a server where I
/// am not in voice.
#[test]
fn nothing_outside_my_voice_channel() {
    let mut harness = witness();
    harness.message(A, voice_joined(CAROL, JEUX, VoiceJoinReason::Joined));
    let elsewhere = [
        voice_joined(4, JEUX, VoiceJoinReason::Moved),
        voice_left(CAROL, JEUX, VoiceLeaveReason::Kicked),
        voice_left(4, JEUX, VoiceLeaveReason::Moved),
        mute(BOB, ServerMute::Muted),
        ServerMessage::ShareStarted {
            share: share_of(BOB, JEUX),
        },
        share_stopped(BOB, JEUX, ShareStopReason::StoppedByAdmin),
    ];
    // Bob moves to "jeux": he is no longer in my channel.
    harness.message(A, voice_left(BOB, SALON, VoiceLeaveReason::Left));
    harness.message(A, voice_joined(BOB, JEUX, VoiceJoinReason::Joined));
    for message in elsewhere.clone() {
        assert!(
            heard(&mut harness, message.clone()).is_empty(),
            "{message:?}"
        );
    }
    // Outside the voice of this server: nothing either.
    harness.intent(Intent::LeaveVoice);
    for message in elsewhere {
        assert!(
            heard(&mut harness, message.clone()).is_empty(),
            "{message:?}"
        );
    }
    let mut other = Harness::new();
    other.connect(1, "Un", Role::Member);
    let left = voice_left(BOB, SALON, VoiceLeaveReason::Kicked);
    assert!(heard(&mut other, left).is_empty());
}

/// F137: my toggles play their sound; microphone cut by an admin, the
/// microphone toggle does nothing and does not ring.
#[test]
fn my_toggles_play_their_cue() {
    let mut harness = witness();
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicMuted]
    );
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicUnmuted]
    );
    assert_eq!(
        cues(&harness.intent(Intent::ToggleDeafen)),
        [CueKind::Deafened]
    );
    assert_eq!(
        cues(&harness.intent(Intent::ToggleDeafen)),
        [CueKind::Undeafened]
    );
    // Headset muted, the microphone toggle reopens everything.
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicUnmuted]
    );
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
    // Outside voice too (the sound is then played alone).
    harness.intent(Intent::LeaveVoice);
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicMuted]
    );
    harness.intent(Intent::ToggleMic);

    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(A, mute(ME, ServerMute::Muted));
    assert!(harness.intent(Intent::ToggleMic).is_empty());
}

/// F138: "Interface sounds" unticked, no sound; the banner stays.
#[test]
fn no_cue_when_interface_sounds_are_off() {
    let mut harness = witness();
    harness.model.prefs.cues.flip_enabled();
    assert!(cues(&harness.message(A, mute(ME, ServerMute::Muted))).is_empty());
    assert!(notice(&harness).is_some());
    harness.intent(Intent::DismissNotice);
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Joined);
    assert!(heard(&mut harness, joined).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleDeafen)).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleDeafen)).is_empty());
    assert!(cues(&harness.intent(Intent::LeaveVoice)).is_empty());
}

/// F138: headset muted, no sound except "Headset muted" itself; the
/// banner stays.
#[test]
fn only_the_deafened_cue_when_deafened() {
    let mut harness = witness();
    assert_eq!(
        cues(&harness.intent(Intent::ToggleDeafen)),
        [CueKind::Deafened]
    );
    assert!(cues(&harness.message(A, mute(ME, ServerMute::Muted))).is_empty());
    assert!(notice(&harness).is_some());
    harness.intent(Intent::DismissNotice);
    let left = voice_left(BOB, SALON, VoiceLeaveReason::Kicked);
    assert!(heard(&mut harness, left).is_empty());
    let status = ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked));
    assert!(cues(&harness.event(A, status)).is_empty());
}
