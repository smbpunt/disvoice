//! Staying with the others: arriving late, orders of all, loadings,
//! advertisements, tries that fail (F534).

use super::*;

/// A latecomer goes there before playing, and lands with the others.
#[test]
fn a_latecomer_starts_where_the_others_are() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Playing, 100.0);
    bench.run(3.0);
    assert_eq!(bench.sim.orders, [], "nothing before the page is ready");
    bench.ready();
    assert!(matches!(bench.sim.orders[0], PlayerOrder::Seek(to) if to.as_secs_f64() > 103.0));
    assert_eq!(bench.sim.orders[1], PlayerOrder::Play);
    bench.run(10.0);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
    assert_eq!(bench.viewer.following(), Following::Together);
}

/// Everything all do is followed, without a word to the server.
#[test]
fn what_all_do_is_followed_and_never_sent_back() {
    for control in [Control::Mine, Control::Others] {
        let mut bench = Bench::playing(control);
        let at = bench.target();
        bench.all_go(PlaybackState::Paused, at);
        bench.run(6.0);
        assert_eq!(bench.sim.state, PlayerState::Paused);
        assert!(bench.gap().abs() < 0.6);
        bench.all_go(PlaybackState::Playing, at);
        bench.run(8.0);
        assert_eq!(bench.sim.state, PlayerState::Playing);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        bench.all_go(PlaybackState::Playing, 20.0);
        bench.run(8.0);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        bench.all.clock.speed = PlaybackSpeed::Double;
        let there = (bench.target() * 1000.0) as u64;
        bench.all.clock.position_ms = PlaybackPosition::new(there).unwrap();
        bench.all.heard_at = bench.now;
        bench.hear();
        bench.run(8.0);
        assert_eq!(bench.sim.speed, 200);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        assert_eq!(bench.controls, [], "{control:?}");
    }
}

/// Opened while all are paused: goes there, stays paused, says nothing. The
/// jump alone would make the player start.
#[test]
fn a_player_opened_during_a_pause_stays_paused() {
    let mut bench = Bench::opened(Control::Mine, PlaybackState::Paused, 90.0);
    bench.ready();
    bench.run(6.0);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    assert!((bench.sim.position - 90.0).abs() < 0.5);
    assert_eq!(bench.controls, []);
}

/// A pause the player ignores is given again, never taken for a "play" of the
/// person.
#[test]
fn an_ignored_pause_is_given_again() {
    let mut bench = Bench::playing(Control::Mine);
    let at = bench.target();
    bench.all_go(PlaybackState::Paused, at);
    // The page lost it.
    bench.sim.state = PlayerState::Playing;
    bench.run(1.5);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    let pauses = bench.sim.orders.iter();
    let pauses = pauses.filter(|order| **order == PlayerOrder::Pause);
    assert_eq!(pauses.count(), 2);
    assert_eq!(bench.controls, []);
}

/// A loading makes it late: it catches up alone, in under 5 s, says nothing.
#[test]
fn a_loading_is_caught_up() {
    for control in [Control::Mine, Control::Others] {
        let mut bench = Bench::playing(control);
        bench.sim.state = PlayerState::Loading;
        bench.sim.loading = 4.0;
        bench.run(4.0);
        assert!(bench.gap() < -3.0);
        bench.run(5.0);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        assert_eq!(bench.seeks(), 1);
        assert_eq!(bench.controls, []);
    }
}

/// An advertisement in the middle: neither a gesture, nor a length, nor a
/// catching up while it lasts; then one jump.
#[test]
fn an_advertisement_is_left_alone_then_caught_up() {
    for control in [Control::Mine, Control::Others] {
        let mut bench = Bench::playing(control);
        bench.sim.advert = 15.0;
        bench.run(15.0);
        assert_eq!(bench.sim.orders, [], "not touched");
        bench.run(6.0);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        assert_eq!(bench.seeks(), 1);
        assert_eq!((bench.controls, bench.reports), (vec![], vec![]));
    }
}

/// Under half a second, nobody is moved.
#[test]
fn a_small_gap_is_left() {
    let mut bench = Bench::playing(Control::Others);
    bench.sim.position = bench.target() + 0.4;
    bench.run(20.0);
    assert_eq!(bench.seeks(), 0);
}

/// 5 s between two jumps, three in a row, then the person is asked; "again"
/// starts over.
#[test]
fn three_failures_then_the_person_is_asked() {
    let mut bench = Bench::playing(Control::Others);
    // Each jump takes longer than the learnt advance can make up for.
    bench.sim.loads_in = 4.0;
    bench.sim.position -= 5.0;
    bench.run(1.0);
    assert_eq!(bench.seeks(), 1);
    bench.run(3.5);
    assert_eq!(bench.seeks(), 1, "at rest");
    bench.run(40.0);
    assert_eq!(bench.seeks(), 3);
    assert_eq!(bench.viewer.following(), Following::Behind);

    bench.sim.loads_in = 0.5;
    let out = bench.viewer.resynchronize(bench.now);
    bench.apply(out);
    bench.run(8.0);
    assert_eq!(bench.seeks(), 4);
    assert_eq!(bench.viewer.following(), Following::Together);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
}

/// The advance is learnt: with slow jumps, the next ones aim further.
#[test]
fn the_advance_of_a_jump_is_learnt() {
    let mut bench = Bench::playing(Control::Others);
    bench.sim.loads_in = 1.25;
    let before = bench.viewer.lead();
    for _ in 0..3 {
        bench.sim.position -= 4.0;
        bench.run(12.0);
    }
    assert!(
        bench.viewer.lead() > before + 0.3,
        "{}",
        bench.viewer.lead()
    );
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
}

/// F533: off the screen, paused by us and kept so whatever starts it; back,
/// it plays where the others are. Nothing of it is sent.
#[test]
fn hidden_it_is_paused_then_back_with_the_others() {
    let mut bench = Bench::playing(Control::Mine);
    bench.show(PlayerShown::Hidden);
    bench.run(3.0);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    bench.sim.state = PlayerState::Playing;
    bench.run(0.5);
    assert_eq!(bench.sim.state, PlayerState::Paused);
    bench.run(20.0);
    bench.show(PlayerShown::Shown);
    bench.run(3.0);
    assert_eq!(bench.sim.state, PlayerState::Playing);
    assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
    assert_eq!(bench.controls, []);
}

/// At the end, nothing starts it again.
#[test]
fn the_end_is_neither_a_pause_nor_a_reason_to_play_again() {
    let mut bench = Bench::playing(Control::Mine);
    bench.all_go(PlaybackState::Playing, LENGTH - 6.0);
    bench.run(12.0);
    assert_eq!(bench.sim.state, PlayerState::Ended);
    bench.sim.orders.clear();
    bench.all_go(PlaybackState::Playing, LENGTH);
    bench.run(3.0);
    assert_eq!(bench.sim.orders, []);
    assert_eq!(bench.controls, []);
}

/// A "play" the page does not take is no pause of the person: given again,
/// and nobody else is stopped.
#[test]
fn an_ignored_play_is_given_again() {
    let mut bench = Bench::playing(Control::Mine);
    bench.show(PlayerShown::Hidden);
    bench.run(5.0);
    bench.sim.orders.clear();
    bench.show(PlayerShown::Shown);
    // The page lost it, twice.
    for _ in 0..2 {
        bench.sim.state = PlayerState::Paused;
        bench.run(4.1);
    }
    bench.run(3.0);
    let plays = bench.sim.orders.iter();
    let plays = plays.filter(|order| **order == PlayerOrder::Play);
    assert_eq!(plays.count(), 3);
    assert_eq!(bench.sim.state, PlayerState::Playing);
    assert_eq!(bench.controls, []);
}

/// F489: an advertisement is on screen too.
#[test]
fn an_advertisement_counts_as_playing() {
    let mut bench = Bench::playing(Control::Others);
    bench.sim.advert = 15.0;
    bench.run(5.0);
    assert!(bench.viewer.plays());
}
