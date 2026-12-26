//! What closes the player around the call (F530): another channel, the voice
//! left or lost, the server gone; and what does not.

use disvoice_protocol::{ChannelPlayback, VoiceLeaveReason};

use super::super::alerts::{JEUX, voice_left};
use super::super::welcome;
use super::watch::watch_of;
use super::*;
use crate::servers::{ConnectionStatus, RetryCause, StopReason};
use crate::state::ServerState;

/// The player closed, the choice to watch over, and nothing more said.
fn over(rig: &mut Rig, name: &str) {
    assert_eq!((rig.host.open_now(), rig.status()), (0, None), "{name}");
    let said = rig.sent.len();
    rig.play(8);
    rig.run(3);
    assert_eq!(rig.host.opened(), 1, "{name}: nothing opens by itself");
    assert_eq!(rig.sent.len(), said, "{name}");
}

/// Moved by an admin: what plays there is not what I chose to watch, even
/// before the server says that I left.
#[test]
fn a_move_to_another_channel_closes_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.harness.states.voice = Some((A, channel(JEUX)));
    rig.message(ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    });
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Moved));
    rig.message(voice_joined(ME, JEUX, VoiceJoinReason::Moved));
    rig.told(PlaybackEvent::PlaybackChanged {
        channel_id: channel(JEUX),
        current: Some(current(
            item(9, PlaybackMedia::Video, BOB),
            PlaybackState::Playing,
            10,
        )),
    });
    over(&mut rig, "moved");
}

/// Thrown out of the voice, or the channel gone: the same as leaving.
#[test]
fn the_voice_taken_away_closes_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.harness.states.voice = None;
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Kicked));
    over(&mut rig, "kicked");
}

fn cut() -> ServerEventKind {
    ServerEventKind::Status(ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    })
}

/// Cut from the server, then back in the channel with the next video: opened
/// alone, once, since the choice holds.
#[test]
fn back_after_a_cut_the_video_of_the_moment_opens() {
    let mut rig = Rig::watching(Role::Member);
    rig.event(cut());
    rig.run(5);
    assert_eq!(rig.host.open_now(), 1);
    let mut welcome = welcome("Alpha", Role::Member);
    let next = item(8, PlaybackMedia::Video, BOB);
    welcome.server.playbacks = vec![ChannelPlayback {
        channel_id: channel(SALON),
        current: current(next, PlaybackState::Playing, 20),
    }];
    let now = rig.harness.model.storage.clock.now();
    let state = ServerState::from_welcome_at(&welcome, now);
    rig.harness.states.servers.insert(A, state);
    rig.event(ServerEventKind::Synchronized);
    rig.event(ServerEventKind::Status(ConnectionStatus::Connected));
    rig.message(voice_joined(ME, SALON, VoiceJoinReason::Joined));
    assert_eq!((rig.host.opened(), rig.host.open_now()), (2, 1));
    assert_eq!(rig.host.most_at_once(), 1);
    rig.ready();
    rig.run(4);
    let entry_id = entry_id(8);
    let watch = PlaybackRequest::WatchPlayback { entry_id };
    assert_eq!(rig.sent.first(), Some(&watch));
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    let there = rig.position.as_secs_f64();
    assert!((23.0..25.5).contains(&there), "{there}");
}

/// The queue ended during the cut: nothing is left to watch.
#[test]
fn back_after_a_cut_with_nothing_playing_the_player_closes() {
    let mut rig = Rig::watching(Role::Member);
    rig.event(cut());
    let now = rig.harness.model.storage.clock.now();
    let state = ServerState::from_welcome_at(&welcome("Alpha", Role::Member), now);
    rig.harness.states.servers.insert(A, state);
    rig.event(ServerEventKind::Synchronized);
    over(&mut rig, "over during the cut");
}

/// The server gone for good, or refused: the voice goes, the player too.
#[test]
fn a_server_that_stops_closes_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.harness.states.voice = None;
    let stopped = ConnectionStatus::Stopped(StopReason::Kicked);
    rig.event(ServerEventKind::Status(stopped));
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    assert_eq!(watch_of(&rig.harness.view()), None);
}

/// F530: "un seul lecteur à la fois", however the videos, the pauses and the
/// screens follow each other.
#[test]
fn there_is_never_a_second_player() {
    let mut rig = Rig::watching(Role::Member);
    for turn in 8..20 {
        rig.intent(Intent::OpenSettings);
        rig.run(if turn % 3 == 0 { 61 } else { 1 });
        rig.play(turn);
        rig.intent(Intent::Cancel);
        rig.ready();
        rig.act(PlaybackIntent::Stop);
        rig.act(PlaybackIntent::Watch);
        rig.ready();
        rig.run(1);
        assert_eq!(rig.host.open_now(), 1, "{turn}");
    }
    assert_eq!(rig.host.most_at_once(), 1);
}
