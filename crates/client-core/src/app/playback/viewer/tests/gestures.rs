//! What a person does in the player: for all if they control, else for them
//! alone or not at all (F534).

use super::*;

fn position_of(action: PlaybackAction) -> f64 {
    match action {
        PlaybackAction::Pause { position_ms }
        | PlaybackAction::Resume { position_ms }
        | PlaybackAction::Seek { position_ms } => position_ms.get() as f64 / 1000.0,
        PlaybackAction::Skip | PlaybackAction::Remove | PlaybackAction::SetSpeed { .. } => {
            panic!("{action:?}")
        }
    }
}

/// The one who controls pauses, jumps, plays again: each is sent once, with
/// the position of the player.
#[test]
fn a_gesture_of_who_controls_is_sent_for_all() {
    let mut bench = Bench::playing(Control::Mine);
    bench.sim.pause();
    let paused_at = bench.sim.position;
    bench.run(2.0);
    assert!(matches!(bench.controls[..], [PlaybackAction::Pause { .. }]));
    assert!((position_of(bench.controls[0]) - paused_at).abs() < 0.01);
    // The server says it to everyone, me included.
    bench.all_go(PlaybackState::Paused, paused_at);
    bench.run(3.0);

    bench.sim.seek(30.0);
    bench.run(2.0);
    assert!(matches!(bench.controls[1..], [PlaybackAction::Seek { .. }]));
    assert!((position_of(bench.controls[1]) - 30.0).abs() < 0.01);
    bench.all_go(PlaybackState::Paused, 30.0);

    bench.sim.play();
    bench.run(2.0);
    assert!(matches!(
        bench.controls[2..],
        [PlaybackAction::Resume { .. }]
    ));
    let resumed = position_of(bench.controls[2]);
    assert!((30.0..32.0).contains(&resumed), "{resumed}");
    bench.sim.orders.clear();
    bench.all_go(PlaybackState::Playing, bench.sim.position);
    bench.run(5.0);
    assert_eq!(bench.controls.len(), 3);
    assert_eq!(bench.sim.orders, [], "already there");
}

#[test]
fn a_jump_while_playing_is_sent_both_ways() {
    for to in [10.0, 150.0] {
        let mut bench = Bench::playing(Control::Mine);
        bench.sim.seek(to);
        bench.run(3.0);
        assert!(matches!(bench.controls[..], [PlaybackAction::Seek { .. }]));
        let sent = position_of(bench.controls[0]);
        assert!((to..to + 1.5).contains(&sent), "{to} {sent}");
        assert_eq!(bench.seeks(), 0);
    }
}

#[test]
fn an_offered_speed_is_sent_and_another_one_put_back() {
    let mut bench = Bench::playing(Control::Mine);
    bench.sim.speed = 150;
    bench.run(1.0);
    let fast = PlaybackAction::SetSpeed {
        speed: PlaybackSpeed::Fast,
    };
    assert_eq!(bench.controls, [fast]);
    bench.sim.speed = 75;
    bench.run(1.0);
    assert_eq!(bench.controls, [fast]);
    assert_eq!(bench.sim.speed, 150);
}

/// Another person's pause holds for them alone; "Join again", or playing in
/// the player, brings them back.
#[test]
fn a_pause_of_another_holds_for_them_alone() {
    let mut bench = Bench::playing(Control::Others);
    bench.sim.pause();
    bench.run(1.0);
    assert_eq!(bench.viewer.following(), Following::Alone);
    // All jump meanwhile: they stay where they are.
    bench.all_go(PlaybackState::Playing, 20.0);
    bench.run(10.0);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    assert_eq!(bench.sim.orders, []);

    let out = bench.viewer.rejoin(bench.now);
    bench.apply(out);
    bench.run(3.0);
    assert_eq!(bench.viewer.following(), Following::Together);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());

    bench.sim.pause();
    bench.run(6.0);
    bench.sim.play();
    bench.run(4.0);
    assert_eq!(bench.viewer.following(), Following::Together);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
    assert_eq!(bench.controls, []);
}

/// Another person's position and speed go back to those of all; so does a
/// video they play during the pause of all.
#[test]
fn the_rest_is_put_back_for_another() {
    let mut bench = Bench::playing(Control::Others);
    bench.sim.seek(10.0);
    bench.run(6.0);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
    bench.sim.speed = 200;
    bench.run(1.0);
    assert_eq!(bench.sim.speed, 100);
    let at = bench.target();
    bench.all_go(PlaybackState::Paused, at);
    bench.run(3.0);
    bench.sim.play();
    bench.run(2.0);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    assert_eq!(bench.controls, []);
    assert_eq!(bench.viewer.following(), Following::Together);
}

/// None of these is a gesture, by anyone: a short pause, a silent page, a
/// pause before the video began, one at its very end.
#[test]
fn what_is_not_a_gesture_is_never_sent() {
    let mut bench = Bench::playing(Control::Mine);
    bench.sim.pause();
    bench.run(0.25);
    bench.sim.state = PlayerState::Playing;
    bench.run(2.0);
    assert_eq!(bench.controls, [], "too short");

    // The page does not answer for 10 s, and is late after that.
    bench.now += Duration::from_secs(10);
    bench.run(8.0);
    assert_eq!(bench.controls, [], "a silence");
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());

    let mut bench = Bench::opened(Control::Mine, PlaybackState::Loading, 0.0);
    bench.ready();
    bench.sim.state = PlayerState::Paused;
    bench.run(5.0);
    assert_eq!(bench.controls, [], "not begun");

    let mut bench = Bench::playing(Control::Mine);
    bench.sim.position = LENGTH - 0.6;
    bench.sim.pause();
    let out = bench.viewer.sampled(bench.now + POLL, &bench.sim.sample());
    bench.apply(out);
    bench.now += POLL;
    bench.run(3.0);
    let pause = |action: &PlaybackAction| matches!(action, PlaybackAction::Pause { .. });
    assert!(!bench.controls.iter().any(pause), "the end");
}

/// Our jump arrived and loads; the person then jumps elsewhere: theirs wins.
#[test]
fn a_jump_during_our_own_loading_is_seen() {
    let mut bench = Bench::playing(Control::Mine);
    bench.sim.loads_in = 3.0;
    bench.all_go(PlaybackState::Playing, 150.0);
    bench.run(1.0);
    bench.sim.seek(40.0);
    bench.run(6.0);
    assert!(matches!(bench.controls[..], [PlaybackAction::Seek { .. }]));
    assert!((40.0..42.0).contains(&position_of(bench.controls[0])));
}

/// F522: the hand may change while the player is open.
#[test]
fn the_hand_changes_with_the_player_open() {
    let mut bench = Bench::playing(Control::Others);
    bench.viewer.set_control(Control::Mine);
    bench.sim.pause();
    bench.run(1.0);
    assert_eq!(bench.controls.len(), 1);
}
