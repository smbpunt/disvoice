//! T218 and F544: the beat, over an hour, a jump, a pause and a change of
//! piece.

use super::*;

/// T218: an hour of music, each wake-up up to 19 ms late: every frame is due
/// exactly 20 ms after the one before, none is missing, and the position is
/// that of the clock.
#[test]
fn an_hour_of_music_does_not_drift() {
    let hour = 3600 * 50;
    let mut bench = Bench::new(cue(1, 3600), &[(1, hour)]);
    bench.answer();
    let mut late = 0;
    while let Some(next) = bench.player.deadline(&bench.desk) {
        late = (late + 7) % 20;
        bench.now = bench.now.max(next + ms(late));
        bench.wake();
        bench.answer();
    }
    let heard = bench.take_heard();
    assert_eq!(heard.len(), hour as usize);
    assert_regular(&heard);
    let start = heard[0].at;
    for one in &heard {
        assert_eq!(one.at - start, FRAME * one.rank);
    }
    assert_eq!(bench.take_told(), [started(ms(0)), Sounded::Over]);
}

/// The real clock never wakes the task exactly on a beat: the piece starts all
/// the same, at the beat it was given.
#[test]
fn a_wake_up_after_the_beat_starts_the_music() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.now = ms(3);
    bench.answer();
    bench.wake();
    assert_eq!(bench.take_heard(), [], "between two beats");
    let next = bench.player.deadline(&bench.desk).unwrap();
    assert_eq!(next, ms(20));
    bench.now = next + ms(1);
    bench.wake();
    assert_eq!(bench.take_heard()[0].at, next);
}

/// T218: a jump to what is already there, forward or a second back, is heard
/// at the next beat: neither silence nor hurry.
#[test]
fn a_short_jump_leaves_no_silence() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(ms(20_005));
    let before = bench.take_heard();
    bench.retake(Motion::Play, s(25));
    bench.run_until(ms(30_005));
    let forward = bench.take_heard();
    assert_eq!(forward[0].rank, 25 * 50);
    let back = position_of(bench.player.rank) - ms(900);
    bench.retake(Motion::Play, back);
    bench.run_until(s(35));
    let all = [before, forward, bench.take_heard()].concat();
    assert_regular(&all);
    assert_eq!(bench.opened().len(), 1);
}

/// T218: a jump elsewhere waits for the program only: one block is enough.
#[test]
fn a_long_jump_starts_with_the_first_block() {
    let mut bench = Bench::new(cue(1, 600), &[(1, 30_000)]);
    bench.run_until(s(10));
    let before = bench.take_heard();
    bench.retake(Motion::Play, s(300));
    bench.run_until(s(12));
    let after = bench.take_heard();
    assert_eq!(after[0].rank, 300 * 50);
    let silence = after[0].at - before.last().unwrap().at;
    assert!(silence <= ms(60), "{silence:?}");
    assert_regular(&after);
    let told = [started(ms(0)), started(s(300))];
    assert_eq!(bench.take_told(), told);
}

/// T218: after a pause of an hour, the music is there at the next beat, one
/// frame per beat; the RTP time followed the real one.
#[test]
fn a_pause_of_an_hour_ends_at_once() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(s(20));
    let before = bench.take_heard();
    // Whoever pauses heard it a little later than it was sent.
    let position = position_of(bench.player.rank) - ms(200);
    bench.retake(Motion::Hold, position);
    let asked = bench.asked.len();
    assert_eq!(bench.player.deadline(&bench.desk), None);
    bench.run_until(s(20 + 3600));
    assert_eq!(bench.take_heard(), []);
    bench.retake(Motion::Play, position);
    bench.run_until(s(20 + 3600 + 5));
    let after = bench.take_heard();
    let wait = after[0].at - s(20 + 3600);
    assert!(wait <= ms(20), "{wait:?}");
    assert_eq!(position_of(after[0].rank), position);
    assert_regular(&after);
    let (silence, samples) = (
        after[0].at - before[0].at,
        after[0].rtp_time - before[0].rtp_time,
    );
    assert_eq!(u128::from(samples), silence.as_millis() * 48);
    assert_eq!(after.len(), 5 * 50 + 1);
    // Nothing was asked during the pause.
    assert!(bench.asked.len() <= asked + 6);
}

/// T218 and F544: the next piece, prepared, takes the beat that follows the
/// last frame.
#[test]
fn the_next_piece_follows_without_a_silence() {
    let next = Some(piece(2));
    let mut bench = Bench::new(Cue { next, ..cue(1, 60) }, &[(1, 60 * 50), (2, 500)]);
    bench.run_until(s(29));
    assert_eq!(bench.opened(), ["video-00001"]);
    bench.run_until(s(31));
    assert_eq!(bench.opened(), ["video-00001", "video-00002"]);
    // Told at the last frame, the playback task answers at once.
    while !bench.told.iter().any(|told| told.2 == Sounded::Over) {
        bench.run_until(bench.now + ms(1));
    }
    bench.follow(cue(2, 10));
    bench.run_until(s(62));
    let heard = bench.take_heard();
    assert_regular(&heard);
    let place = heard.iter().position(|one| one.piece == 2).unwrap();
    assert_eq!((heard[place - 1].rank, heard[place].rank), (2_999, 0));
    assert_eq!(bench.opened().len(), 2, "not opened again");
}

/// The server did not run for a while: what was due then is not heard, but for
/// the last hundred milliseconds, and the music stays where the clock is.
#[test]
fn a_late_server_does_not_slow_the_music_down() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(s(10));
    let before = bench.take_heard();
    bench.now = s(12);
    bench.wake();
    let burst = bench.take_heard();
    assert_eq!(burst.len(), 5);
    let gone = burst[4].at - before[0].at;
    assert_eq!(gone, FRAME * burst[4].rank);
}
