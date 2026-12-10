//! Alertes sonores (F135 à F138) : un test par ligne du tableau du § 3 de
//! `docs/v1.3/spec.md`, cible et témoin ; rien hors de mon canal vocal, sauf ce
//! qui me vise ; mes bascules ; « Sons d'interface » décoché et casque
//! coupé.

use disvoice_protocol::{
    ChannelAudience, Role, ServerMessage, ServerMute, ShareStopReason, VoiceJoinReason,
    VoiceLeaveReason,
};

use super::alerts::{
    A, JEUX, cues, in_salon, notice, share_of, voice_joined, voice_left, with_voice_channel,
};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::intent::Intent;
use crate::audio::{CueKind, MuteState, Toggle};
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

/// Carol, troisième utilisateur.
const CAROL: u64 = 3;

/// Dans le salon avec Bob (déjà là) ; « jeux » existe à côté.
fn witness() -> Harness {
    let mut harness = in_salon(Role::Member);
    with_voice_channel(&mut harness, ChannelAudience::Everyone);
    harness
}

/// Son entendu par le témoin pour ce message, sans bandeau.
fn heard(harness: &mut Harness, message: ServerMessage) -> Vec<CueKind> {
    let commands = harness.message(A, message);
    assert_eq!(notice(harness), None, "rien d'affiché pour un témoin");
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

/// Arrivée d'un participant : « Arrivée » pour le témoin.
#[test]
fn row_arrival() {
    let mut harness = witness();
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Joined);
    assert_eq!(heard(&mut harness, joined), [CueKind::Joined]);
}

/// Départ volontaire, perte de connexion, canal devenu réservé (et canal
/// supprimé) : « Départ » pour le témoin.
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

/// Déplacé par un admin dans mon canal : même son pour la cible (voir
/// `row_moved_by_an_admin`) et le témoin.
#[test]
fn row_moved_into_my_channel() {
    let mut harness = witness();
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Moved);
    assert_eq!(heard(&mut harness, joined), [CueKind::MovedIn]);
}

/// Déplacé par un admin hors de mon canal : « Déplacé (départ) », pas
/// « Départ » ; rien pour l'arrivée dans l'autre canal.
#[test]
fn row_moved_out_of_my_channel() {
    let mut harness = witness();
    let left = voice_left(BOB, SALON, VoiceLeaveReason::Moved);
    assert_eq!(heard(&mut harness, left), [CueKind::MovedOut]);
    let joined = voice_joined(BOB, JEUX, VoiceJoinReason::Moved);
    assert!(heard(&mut harness, joined).is_empty());
}

/// Micro coupé, puis rétabli, par un admin : même son que la cible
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

/// Sorti du vocal, expulsé, banni : même son que la cible.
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

/// Expulsé, banni : la cible les entend à la fin de sa session, pas à sa
/// sortie du vocal qui la précède (un seul son).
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

/// Partage démarré : « Partage démarré » pour le témoin, rien pour le
/// partageur.
#[test]
fn row_share_started() {
    let mut harness = witness();
    let started = |who| ServerMessage::ShareStarted {
        share: share_of(who, SALON),
    };
    assert_eq!(heard(&mut harness, started(BOB)), [CueKind::ShareStarted]);
    assert!(heard(&mut harness, started(ME)).is_empty());
}

/// Partage arrêté par un admin : même son que la cible ; un arrêt par le
/// partageur ne sonne pas.
#[test]
fn row_share_stopped_by_an_admin_witnessed() {
    let mut harness = witness();
    let by_admin = share_stopped(BOB, SALON, ShareStopReason::StoppedByAdmin);
    assert_eq!(
        heard(&mut harness, by_admin),
        [CueKind::ShareStoppedByAdmin]
    );
    for reason in [
        ShareStopReason::Stopped,
        ShareStopReason::LeftVoice,
        ShareStopReason::NotAllowed,
    ] {
        assert!(heard(&mut harness, share_stopped(BOB, SALON, reason)).is_empty());
    }
}

/// Nommé admin, rôle admin retiré : rien pour le témoin.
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

/// Rien hors de mon canal vocal : autre canal du serveur, ou serveur où je
/// ne suis pas en vocal.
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
    // Bob passe dans « jeux » : il n'est plus dans mon canal.
    harness.message(A, voice_left(BOB, SALON, VoiceLeaveReason::Left));
    harness.message(A, voice_joined(BOB, JEUX, VoiceJoinReason::Joined));
    for message in elsewhere.clone() {
        assert!(
            heard(&mut harness, message.clone()).is_empty(),
            "{message:?}"
        );
    }
    // Hors du vocal de ce serveur : rien non plus.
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

/// F137 : mes bascules jouent leur son ; micro coupé par un admin, la
/// bascule micro ne fait rien et ne sonne pas.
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
    // Casque coupé, la bascule micro rouvre tout.
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(
        cues(&harness.intent(Intent::ToggleMic)),
        [CueKind::MicUnmuted]
    );
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
    // Hors du vocal aussi (le son est alors joué seul).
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

/// F138 : « Sons d'interface » décoché, aucun son ; le bandeau reste.
#[test]
fn no_cue_when_interface_sounds_are_off() {
    let mut harness = witness();
    harness.model.prefs.audio.cues = Toggle::Off;
    assert!(cues(&harness.message(A, mute(ME, ServerMute::Muted))).is_empty());
    assert!(notice(&harness).is_some());
    harness.intent(Intent::DismissNotice);
    let joined = voice_joined(CAROL, SALON, VoiceJoinReason::Joined);
    assert!(heard(&mut harness, joined).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleDeafen)).is_empty());
    assert!(cues(&harness.intent(Intent::ToggleDeafen)).is_empty());
    assert!(cues(&harness.intent(Intent::LeaveVoice)).is_empty());
}

/// F138 : casque coupé, aucun son sauf « Casque coupé » lui-même ; le
/// bandeau reste.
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
