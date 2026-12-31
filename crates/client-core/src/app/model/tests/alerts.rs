//! Red banner of admin actions that target me (F134, F135): one
//! test per row of the table of § 2 of `docs/v1.3/spec.md`, exact text and sound
//! of the event, whichever server is displayed.

use crate::state::Role;
use crate::state::role::fixtures;
use disvoice_protocol::{
    BanExpiry, Bitrate, ChannelAudience, ChannelInfo, ChannelKind, ChannelName, Position,
    ServerMessage, ServerMute, ShareAudio, ShareInfo, SharePolicy, ShareSource, ShareStopReason,
    Timestamp, VoiceJoinReason, VoiceLeaveReason,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::{Field, Intent};
use crate::app::view::MainView;
use crate::audio::CueKind;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

pub(super) const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);
/// Voice channel added by [`with_voice_channel`].
pub(super) const JEUX: u64 = 9;

pub(super) fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

pub(super) fn notice(harness: &Harness) -> Option<String> {
    harness.view().said().map(str::to_owned)
}

pub(super) fn voice_joined(who: u64, channel_id: u64, reason: VoiceJoinReason) -> ServerMessage {
    ServerMessage::VoiceJoined {
        user_id: user(who),
        channel_id: channel(channel_id),
        server_mute: ServerMute::Unmuted,
        self_voice: disvoice_protocol::SelfVoice::Open,
        reason,
    }
}

pub(super) fn voice_left(who: u64, channel_id: u64, reason: VoiceLeaveReason) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id: user(who),
        channel_id: channel(channel_id),
        reason,
    }
}

pub(super) fn share_of(who: u64, channel_id: u64) -> ShareInfo {
    ShareInfo {
        user_id: user(who),
        channel_id: channel(channel_id),
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    }
}

/// Voice channel "jeux" (reserved to admins if requested), added to the
/// server layout.
pub(super) fn with_voice_channel(harness: &mut Harness, audience: ChannelAudience) {
    let state = harness.states.servers.get(&A).expect("serveur");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    channels.push(jeux(audience));
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
}

fn jeux(audience: ChannelAudience) -> ChannelInfo {
    ChannelInfo {
        id: channel(JEUX),
        category_id: None,
        name: ChannelName::new("jeux").unwrap(),
        kind: ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: SharePolicy::Everyone,
            bitrate: Bitrate::DEFAULT,
            webcam: SharePolicy::Everyone,
        },
        position: Position(1),
        history: disvoice_protocol::HistoryMode::default(),
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }
}

/// Connected to "Un" (displayed) and to "Deux", in the room of "Un";
/// the sound of my arrival is passed.
pub(super) fn in_salon(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(A));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
    harness
}

/// Microphone cut, then restored, by an admin: existing text, sound, even
/// outside voice and on a server that is not displayed.
#[test]
fn row_mic_muted_and_restored_by_an_admin() {
    let mut harness = in_salon(Role::Member);
    let muted = |state| ServerMessage::ServerMuteChanged {
        user_id: user(ME),
        state,
    };
    let commands = harness.message(A, muted(ServerMute::Muted));
    assert_eq!(cues(&commands), [CueKind::AdminMuted]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » a coupé votre micro : seul un admin peut le rétablir")
    );
    // On "Deux", where I am not in voice and which is not displayed.
    let commands = harness.message(B, muted(ServerMute::Unmuted));
    assert_eq!(cues(&commands), [CueKind::AdminUnmuted]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Deux » a rétabli votre micro")
    );
}

/// Moved: "Moved (arrival)", then neither arrival nor departure for my
/// own presences that follow.
#[test]
fn row_moved_by_an_admin() {
    let mut harness = in_salon(Role::Member);
    with_voice_channel(&mut harness, ChannelAudience::Everyone);
    harness.states.voice = Some((A, channel(JEUX)));
    let commands = harness.message(
        A,
        ServerMessage::VoiceMoved {
            channel_id: channel(JEUX),
        },
    );
    assert_eq!(cues(&commands), [CueKind::MovedIn]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a déplacé dans « jeux »")
    );
    let left = harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Moved));
    let joined = harness.message(A, voice_joined(ME, JEUX, VoiceJoinReason::Moved));
    assert!(cues(&left).is_empty() && cues(&joined).is_empty());
}

/// Moved to a reserved channel I do not yet see (invited
/// member): the sound right away, the banner with the name when the refreshed
/// view shows it.
#[test]
fn moved_into_a_reserved_channel_names_it_once_seen() {
    let mut harness = in_salon(Role::Member);
    harness.states.voice = Some((A, channel(JEUX)));
    let moved = ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    };
    assert_eq!(cues(&harness.message(A, moved)), [CueKind::MovedIn]);
    assert_eq!(notice(&harness), None);
    let mut snapshot = super::welcome("Un", Role::Member).server;
    snapshot.channels.push(jeux(ChannelAudience::Admins));
    harness.message(A, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a déplacé dans « jeux »")
    );
}

/// Removed from voice.
#[test]
fn row_removed_from_voice() {
    let mut harness = in_salon(Role::Member);
    harness.states.voice = None;
    let commands = harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Removed));
    assert_eq!(cues(&commands), [CueKind::Removed]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a sorti du canal vocal")
    );
}

/// Share stopped by an admin.
#[test]
fn row_share_stopped_by_an_admin() {
    let mut harness = in_salon(Role::Member);
    harness.message(
        A,
        ServerMessage::ShareStarted {
            share: share_of(ME, SALON),
        },
    );
    let commands = harness.message(
        A,
        ServerMessage::ShareStopped {
            user_id: user(ME),
            channel_id: channel(SALON),
            reason: ShareStopReason::StoppedByAdmin,
        },
    );
    assert_eq!(cues(&commands), [CueKind::ShareInterrupted]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » a arrêté votre partage d'écran")
    );
}

/// Kicked and banned: the "offline" page does not change, the banner
/// is added to it, with the sound.
fn stopped(harness: &mut Harness, reason: StopReason) -> Vec<CueKind> {
    harness.states.voice = None;
    let status = ServerEventKind::Status(ConnectionStatus::Stopped(reason));
    cues(&harness.event(A, status))
}

fn offline_status(harness: &Harness) -> String {
    match harness.view().main {
        MainView::Offline(offline) => offline.status,
        other => panic!("offline page expected, got {other:?}"),
    }
}

#[test]
fn row_kicked() {
    let mut harness = in_salon(Role::Member);
    assert_eq!(stopped(&mut harness, StopReason::Kicked), [CueKind::Kicked]);
    assert_eq!(offline_status(&harness), "Expulsé par un admin");
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a expulsé du serveur")
    );
}

#[test]
fn row_banned_permanently_or_until_a_date() {
    let mut harness = in_salon(Role::Member);
    let banned = StopReason::Banned(BanExpiry::Permanent);
    assert_eq!(stopped(&mut harness, banned), [CueKind::Banned]);
    assert_eq!(
        offline_status(&harness),
        "Banni définitivement de ce serveur"
    );
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a banni définitivement")
    );

    let mut harness = in_salon(Role::Member);
    let until = BanExpiry::Until {
        at: Timestamp(1_795_784_709_000),
    };
    assert_eq!(
        stopped(&mut harness, StopReason::Banned(until)),
        [CueKind::Banned]
    );
    assert_eq!(offline_status(&harness), "Banni jusqu'au 27/11/2026 13:05");
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a banni jusqu'au 27/11/2026 13:05")
    );
}

#[test]
fn a_ban_read_while_connecting_raises_nothing() {
    let mut harness = in_salon(Role::Member);
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: crate::servers::RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(cut));
    let banned = StopReason::Banned(BanExpiry::Permanent);
    assert!(stopped(&mut harness, banned).is_empty());
    assert_eq!(
        offline_status(&harness),
        "Banni définitivement de ce serveur"
    );
    assert_eq!(notice(&harness), None);
}

pub(super) fn role(who: u64, role: Role) -> ServerMessage {
    match who {
        ME => fixtures::my_role(role),
        _ => fixtures::role_of(user(who), role),
    }
}

/// Named admin; becoming admin through one's own token displays nothing and does not
/// ring.
#[test]
fn row_promoted_but_not_by_my_own_token() {
    let mut harness = in_salon(Role::Member);
    let commands = harness.message(A, role(ME, Role::Admin));
    assert_eq!(cues(&commands), [CueKind::Promoted]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a nommé admin")
    );

    let mut harness = in_salon(Role::Member);
    harness.intent(Intent::OpenAdminToken);
    harness.intent(Intent::Edit(Field::AdminToken, "ab".repeat(16)));
    harness.intent(Intent::RedeemToken);
    // The roles are told again meanwhile, mine being the same.
    harness.message(A, role(ME, Role::Member));
    let commands = harness.message(A, role(ME, Role::Admin));
    assert!(cues(&commands).is_empty());
    assert_eq!(notice(&harness), None);
    // The token served, a following promotion is announced again.
    harness.message(A, role(ME, Role::Member));
    harness.message(A, role(ME, Role::Admin));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a nommé admin")
    );
}

/// Admin role removed; if it makes me leave a reserved channel, I see
/// only "removed the admin role", with no other sound.
#[test]
fn row_demoted_even_when_leaving_a_reserved_channel() {
    let mut harness = in_salon(Role::Admin);
    with_voice_channel(&mut harness, ChannelAudience::Admins);
    harness.intent(Intent::JoinVoice(channel(JEUX)));
    harness.message(A, voice_joined(ME, JEUX, VoiceJoinReason::Joined));
    let commands = harness.message(A, role(ME, Role::Member));
    assert_eq!(cues(&commands), [CueKind::Demoted]);
    let demoted = Some("Un admin de « Un » vous a retiré le rôle admin");
    assert_eq!(notice(&harness).as_deref(), demoted);
    harness.states.voice = None;
    let commands = harness.message(A, voice_left(ME, JEUX, VoiceLeaveReason::Restricted));
    assert!(cues(&commands).is_empty());
    assert_eq!(notice(&harness).as_deref(), demoted);
}

/// Channel made reserved: it has already disappeared from the state when I leave it;
/// its name is kept for the banner.
#[test]
fn row_channel_became_reserved() {
    let mut harness = in_salon(Role::Member);
    let state = harness.states.servers.get(&A).expect("serveur");
    let categories = state.categories().to_vec();
    let channels = state
        .channels()
        .iter()
        .filter(|info| info.id != channel(SALON))
        .cloned()
        .collect();
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    harness.states.voice = None;
    let commands = harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Restricted));
    assert_eq!(cues(&commands), [CueKind::Removed]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some(
            "Le canal « salon » de « Un » est maintenant réservé aux admins : vous avez quitté son vocal"
        )
    );
}

/// One message at a time: the last replaces the previous one, whichever
/// server; "Close" removes it.
#[test]
fn one_banner_at_a_time_whatever_the_shown_server() {
    let mut harness = in_salon(Role::Member);
    harness.message(B, role(ME, Role::Admin));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Deux » vous a nommé admin")
    );
    harness.message(A, role(ME, Role::Admin));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin de « Un » vous a nommé admin")
    );
    harness.close_notice();
    assert_eq!(notice(&harness), None);
}
