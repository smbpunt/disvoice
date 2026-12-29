//! What the player tells the server: "it plays", blocked, live (F534, F536).

use super::*;
use crate::player::PlayerFault;

/// Sent once the position has really advanced for a second, with where it is.
#[test]
fn it_plays_is_told_once_the_position_advances() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Loading, 0.0);
    bench.sim.loads_in = 6.0;
    bench.ready();
    bench.run(6.0);
    assert_eq!(bench.reports, [], "it loads");
    bench.run(0.75);
    assert_eq!(bench.reports, [], "not for long enough");
    bench.run(10.0);
    let [
        PlaybackReport::Playing {
            duration_ms,
            position_ms,
        },
    ] = bench.reports[..]
    else {
        panic!("{:?}", bench.reports);
    };
    assert_eq!(duration_ms.get(), 212_000);
    assert!((1000..2000).contains(&position_ms.get()), "{position_ms}");
}

/// The advertisement of the start is not the video playing.
#[test]
fn an_advertisement_first_is_not_the_video() {
    let mut bench = Bench::opened(Control::Mine, PlaybackState::Loading, 0.0);
    bench.ready();
    bench.sim.advert = 15.0;
    bench.run(15.0);
    assert_eq!(bench.reports, []);
    assert_eq!(bench.viewer.following(), Following::Starting);
    bench.run(4.0);
    assert_eq!(bench.reports.len(), 1);
}

/// A length corrected by half a second or more is told again; one that never
/// was an advertisement ends up believed.
#[test]
fn a_changed_length_is_told_again() {
    let mut bench = Bench::playing(Control::Mine);
    bench.sim.length = LENGTH + 0.3;
    bench.run(3.0);
    assert_eq!(bench.reports, []);
    bench.sim.length = LENGTH + 1.0;
    bench.run(1.0);
    assert_eq!(bench.reports.len(), 1);
    bench.all_go(PlaybackState::Playing, 10.0);
    bench.run(3.0);
    bench.sim.length = 400.0;
    bench.run(100.0);
    assert_eq!(bench.reports.len(), 1);
    bench.run(90.0);
    assert_eq!(bench.reports.len(), 2);
}

/// F536: refused by YouTube, told; broken here, seen here only.
#[test]
fn only_a_refusal_of_youtube_is_told() {
    let bench = Bench::opened(Control::Others, PlaybackState::Loading, 0.0);
    let refused = bench.viewer.failed(PlayerFault::Refused);
    assert_eq!(refused, [Out::Report(PlaybackReport::Blocked)]);
    assert_eq!(bench.viewer.failed(PlayerFault::Broken), []);
}

/// F520: no length once ready, then far from any place asked for.
#[test]
fn a_live_betrays_itself_by_its_place() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Loading, 0.0);
    bench.sim.length = 0.0;
    bench.ready();
    bench.sim.length = 7200.0;
    bench.sim.position = 7100.0;
    bench.run(4.0);
    assert_eq!(bench.reports, [PlaybackReport::Live]);
}

/// Its length may come first, while it still loads.
#[test]
fn a_live_whose_length_comes_first_is_still_one() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Loading, 0.0);
    bench.sim.length = 0.0;
    bench.ready();
    bench.sim.length = 7200.0;
    bench.run(0.25);
    bench.sim.position = 7100.0;
    bench.run(4.0);
    assert_eq!(bench.reports, [PlaybackReport::Live]);
}

/// A video whose length only came late is no live, even for a latecomer.
#[test]
fn a_late_length_is_not_a_live() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Playing, 90.0);
    bench.sim.length = 0.0;
    bench.ready();
    bench.sim.length = LENGTH;
    bench.sim.position = 91.0;
    bench.run(60.0);
    let playing = |report: &PlaybackReport| matches!(report, PlaybackReport::Playing { .. });
    assert!(bench.reports.iter().all(playing), "{:?}", bench.reports);
    assert_eq!(bench.reports.len(), 1);
}

/// F520: nor is one in which a person jumps far ahead, playing or paused,
/// even if the page was not heard meanwhile.
#[test]
fn a_jump_by_hand_is_not_a_live() {
    for silence in [0.0, 5.0] {
        let mut bench = Bench::opened(Control::Mine, PlaybackState::Loading, 0.0);
        bench.sim.length = 0.0;
        bench.ready();
        bench.sim.length = LENGTH;
        bench.run(5.0);
        assert_eq!(bench.reports.len(), 1, "it plays");
        bench.sim.seek(150.0);
        bench.now += Duration::from_secs_f64(silence);
        bench.run(5.0);
        bench.sim.pause();
        bench.run(2.0);
        bench.sim.seek(200.0);
        bench.sim.play();
        bench.run(5.0);
        assert!(!bench.reports.contains(&PlaybackReport::Live), "{silence}");
    }
}

/// F520: a jump before it has begun here, its length late too: the server knows
/// how long it is, so it is no live.
#[test]
fn a_jump_before_it_begins_is_not_a_live() {
    let mut bench = Bench::opened(Control::Mine, PlaybackState::Loading, 0.0);
    bench.sim.length = 0.0;
    bench.ready();
    bench.sim.length = LENGTH;
    bench.sim.seek(150.0);
    bench.run(6.0);
    assert!(!bench.reports.contains(&PlaybackReport::Live));
    assert!(!bench.reports.is_empty(), "it plays");
}

/// F520: past its length it is a live, even if the server repeats that length:
/// it had it from this very player.
#[test]
fn a_live_past_the_length_all_know_is_still_one() {
    let mut bench = Bench::opened(Control::Others, PlaybackState::Loading, 0.0);
    bench.sim.length = 0.0;
    bench.ready();
    bench.sim.length = LENGTH;
    bench.run(2.0);
    assert!(!bench.reports.contains(&PlaybackReport::Live));
    let past = PlayerSample {
        sound: None,
        position: Duration::from_secs_f64(LENGTH + 3.0),
        ..bench.sim.sample()
    };
    assert_eq!(past.state, PlayerState::Playing);
    let out = bench.viewer.sampled(bench.now + POLL, &past);
    bench.apply(out);
    assert!(bench.reports.contains(&PlaybackReport::Live));
}

/// F534: nobody watched any more, so the video waited; the player back on
/// screen says again that it plays, for the clock of all to go on.
#[test]
fn it_plays_is_told_again_when_the_server_waits() {
    let mut bench = Bench::playing(Control::Others);
    let at = bench.target();
    bench.show(PlayerShown::Hidden);
    bench.all_go(PlaybackState::Waiting, at);
    bench.run(5.0);
    assert_eq!(bench.reports, []);
    bench.show(PlayerShown::Shown);
    bench.all_go(PlaybackState::Loading, at);
    bench.run(4.0);
    let [PlaybackReport::Playing { position_ms, .. }] = bench.reports[..] else {
        panic!("told once: {:?}", bench.reports);
    };
    let told = position_ms.get() as f64 / 1000.0;
    assert!((told - at).abs() < 2.0, "{told} for {at}");
}
