//! What the player and the server tell each other (F522, F526, F534), and
//! what is left of it after a cut.

use disvoice_protocol::{ChannelPlayback, ErrorCode, PlaybackAction, PriorityEvent, PriorityState};

use super::super::{slide, welcome};
use super::*;
use crate::app::command::Purpose;
use crate::app::intent::Slider;
use crate::player::PlayerVolume;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, VoiceStatus};
use crate::state::ServerState;

/// Paused in the player by the person, the page still.
fn pauses(rig: &mut Rig) {
    rig.playing = false;
    rig.run(2);
}

/// F522, F534: a pause by who controls is sent; by another, it stays here
/// until "Join again".
#[test]
fn a_pause_holds_for_all_only_by_who_controls() {
    let mut rig = Rig::watching(Role::Admin);
    pauses(&mut rig);
    let [PlaybackRequest::ControlPlayback { entry_id, action }] = &rig.sent[..] else {
        panic!("one gesture: {:?}", rig.sent);
    };
    let PlaybackAction::Pause { position_ms } = action else {
        panic!("a pause: {action:?}");
    };
    assert_eq!(*entry_id, self::entry_id(7));
    assert!((68_000..69_000).contains(&position_ms.get()));

    let mut rig = Rig::watching(Role::Member);
    pauses(&mut rig);
    assert_eq!(rig.sent, []);
    assert_eq!(rig.status(), Some(PlayerStatus::Alone));
    rig.act(PlaybackIntent::Rejoin);
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    assert!((rig.position.as_secs_f64() - 73.0).abs() < 1.5);
}

/// A gesture the server refuses is undone here.
#[test]
fn a_refused_gesture_is_put_back() {
    let mut rig = Rig::watching(Role::Admin);
    pauses(&mut rig);
    assert!(!rig.playing);
    let model = &mut rig.harness.model;
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    let commands = model.request_answered(A, Purpose::Playback, refused, &rig.harness.states);
    rig.carry_out(commands);
    assert!(rig.playing);
}

/// F526: common volume, mine, a priority speaker, my headset: each is given
/// to the player, and only when it changes.
#[test]
fn every_volume_reaches_the_player() {
    let mut rig = Rig::watching(Role::Member);
    let ordered = |rig: &mut Rig| {
        let calls = std::mem::take(&mut rig.calls);
        let volumes = calls.into_iter().filter_map(|call| match call {
            FakeCall::Ordered(PlayerOrder::SetVolume(volume)) => Some(volume.percent()),
            _ => None,
        });
        volumes.collect::<Vec<_>>()
    };
    rig.volume(80);
    assert_eq!(ordered(&mut rig), [40]);
    rig.intent(slide(Slider::PlaybackVolume, 1000));
    rig.intent(Intent::ReleaseSlider(Slider::PlaybackVolume));
    assert_eq!(ordered(&mut rig).last(), Some(&80));
    let speaks = |state| {
        ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state,
        })
    };
    rig.message(speaks(PriorityState::Priority));
    let lowered = ordered(&mut rig);
    assert!(lowered.len() == 1 && lowered[0] < 80, "{lowered:?}");
    rig.message(speaks(PriorityState::Normal));
    assert_eq!(ordered(&mut rig), [80]);
    rig.intent(Intent::ToggleDeafen);
    assert_eq!(ordered(&mut rig), [0]);
    rig.intent(Intent::ToggleDeafen);
    assert_eq!(ordered(&mut rig), [80]);
    rig.volume(80);
    rig.intent(Intent::DismissNotice);
    assert!(ordered(&mut rig).is_empty());
}

/// F526: the page loses what it is told before it is ready; a headset cut in
/// the meantime stays cut, from the first sound.
#[test]
fn a_volume_changed_while_it_opens_is_given_before_it_plays() {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.play(7);
    rig.act(PlaybackIntent::Watch);
    rig.intent(Intent::ToggleDeafen);
    let ordered = |rig: &mut Rig| {
        let mut calls = std::mem::take(&mut rig.calls);
        calls.retain(|call| matches!(call, FakeCall::Ordered(_)));
        calls
    };
    assert_eq!(ordered(&mut rig), [], "the page would lose it");
    rig.ready();
    let silent = PlayerOrder::SetVolume(PlayerVolume::from_level(0.0));
    let calls = ordered(&mut rig);
    assert_eq!(calls.first(), Some(&FakeCall::Ordered(silent)));
    assert!(calls.contains(&FakeCall::Ordered(PlayerOrder::Play)));
    let volumes = calls
        .iter()
        .filter(|call| **call == FakeCall::Ordered(silent));
    assert_eq!(volumes.count(), 1);
}

/// F535: the clock heard again after a voice cut is a fresh one, asked for
/// once, and only with something that plays.
#[test]
fn a_fresh_position_is_asked_after_a_voice_cut() {
    let fetch = PlaybackRequest::FetchPlayback {
        channel_id: channel(SALON),
    };
    let voice = |rig: &mut Rig, status| rig.event(ServerEventKind::Voice(status));
    let back = || VoiceStatus::Connected(channel(SALON));
    let cut = || VoiceStatus::Interrupted(channel(SALON));
    let mut rig = Rig::watching(Role::Member);
    voice(&mut rig, back());
    assert_eq!(rig.sent, []);
    voice(&mut rig, cut());
    voice(&mut rig, back());
    assert_eq!(rig.sent, [fetch]);
    voice(&mut rig, back());
    assert_eq!(rig.sent.len(), 1);
    assert_eq!(rig.host.opened(), 1, "the player stays");

    let mut rig = Rig::new(Role::Member);
    voice(&mut rig, cut());
    voice(&mut rig, back());
    assert_eq!(rig.sent, []);
}

/// F533, F534: cut from the server, the player goes on; back, the server has
/// forgotten and is told again.
#[test]
fn the_server_is_told_again_after_a_cut() {
    let mut rig = Rig::watching(Role::Member);
    rig.volume(10);
    rig.calls.clear();
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    rig.event(ServerEventKind::Status(cut));
    rig.run(5);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));

    let mut welcome = welcome("Alpha", Role::Member);
    welcome.server.playbacks = vec![ChannelPlayback {
        channel_id: channel(SALON),
        current: current(
            item(7, PlaybackMedia::Video, BOB),
            PlaybackState::Playing,
            73,
        ),
    }];
    let now = rig.harness.model.storage.clock.now();
    let state = ServerState::from_welcome_at(&welcome, now);
    rig.harness.states.servers.insert(A, state);
    rig.event(ServerEventKind::Synchronized);
    rig.event(ServerEventKind::Status(ConnectionStatus::Connected));
    assert_eq!(rig.sent, [], "not from outside the channel");
    rig.message(voice_joined(ME, SALON, VoiceJoinReason::Joined));
    let entry_id = entry_id(7);
    assert_eq!(rig.sent, [PlaybackRequest::WatchPlayback { entry_id }]);
    rig.run(3);
    assert_eq!(rig.host.opened(), 1, "the same player all along");
    let louder = |call: &FakeCall| matches!(call, FakeCall::Ordered(PlayerOrder::SetVolume(_)));
    assert!(!rig.calls.iter().any(louder), "{:?}", rig.calls);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
}

/// What a closed player says late is ignored.
#[test]
fn a_player_already_closed_is_not_heard() {
    let mut rig = Rig::watching(Role::Member);
    let before = rig.host.opened();
    rig.play(8);
    rig.sent.clear();
    let late = PlayerId(u64::try_from(before).unwrap());
    let failed = PlayerEvent::Failed(crate::player::PlayerFault::Refused);
    rig.act(PlaybackIntent::Player(late, failed));
    assert_eq!((rig.host.open_now(), rig.sent.len()), (1, 0));
    assert_eq!(rig.status(), Some(PlayerStatus::Loading));
}

/// Nothing to follow, nothing wakes the engine; paused, the page is still
/// asked, since a click in it may resume.
#[test]
fn nothing_wakes_the_engine_without_a_player() {
    let mut rig = Rig::new(Role::Member);
    assert_eq!(rig.harness.model.playback_due_in(), None);
    rig.play(7);
    assert_eq!(rig.harness.model.playback_due_in(), None);
    let rig = Rig::watching(Role::Member);
    assert!(rig.harness.model.playback_due_in().is_some());
}
