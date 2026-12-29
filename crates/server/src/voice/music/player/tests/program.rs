//! A program that is slow, that fails, or that is gone (F544, F549).

use disvoice_protocol::companion::CompanionFailure;

use super::*;

const BROKEN: CompanionFailure = CompanionFailure::YoutubeUnavailable;

/// The sound does not come fast enough: the music stops where it is, says so
/// once, and starts again there by itself once a second is ready.
#[test]
fn a_slow_program_makes_the_music_wait() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(ms(1));
    bench.run_alone_until(s(60));
    let heard = bench.take_heard();
    assert_eq!(heard.len(), 500, "the ten seconds in advance");
    assert_eq!(bench.take_told(), [started(ms(0)), Sounded::Dry]);
    bench.run_until(s(61));
    assert_eq!(bench.take_told(), [started(s(10))]);
    assert_eq!(bench.take_heard()[0].rank, 500);
}

/// F549: the program is lost, what was received plays on; another one is asked
/// for the rest, and nothing is heard twice nor missed.
#[test]
fn another_program_goes_on_where_the_first_was() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(s(20));
    let connect = |bench: &mut Bench, program| {
        bench.desk.connect(program);
        bench.player.reconnect(bench.now, &mut bench.desk);
    };
    connect(&mut bench, None);
    bench.run_until(s(25));
    let (program, asks) = mpsc::unbounded_channel();
    bench.asks = asks;
    connect(&mut bench, Some(program));
    bench.run_until(s(40));
    let heard = bench.take_heard();
    assert_regular(&heard);
    assert!(heard.iter().zip(0..).all(|(one, rank)| one.rank == rank));
    assert_eq!(bench.take_told(), [started(ms(0))]);
    assert_eq!(bench.opened().len(), 2);
    // Gone for longer than what is in advance.
    connect(&mut bench, None);
    bench.run_until(s(100));
    assert_eq!(bench.take_told(), [Sounded::Dry]);
    let rank = bench.player.rank;
    let (program, asks) = mpsc::unbounded_channel();
    bench.asks = asks;
    connect(&mut bench, Some(program));
    bench.run_until(s(101));
    assert_eq!(bench.take_told(), [started(position_of(rank))]);
}

/// A piece that breaks is heard as far as it came, then said to have failed;
/// the next take tries it again from there.
#[test]
fn a_broken_piece_is_heard_as_far_as_it_came() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.run_until(s(20));
    bench.event(StreamId(1), StreamEvent::Failed(BROKEN));
    assert_eq!(bench.take_told(), [started(ms(0))]);
    bench.run_until(s(60));
    assert_eq!(bench.take_told(), [Sounded::Failed(BROKEN)]);
    let (heard, asked) = (bench.take_heard(), bench.asked.len());
    assert_regular(&heard);
    assert!(heard.len() > 20 * 50 + 400);
    bench.run_until(s(90));
    assert_eq!(bench.asked.len(), asked, "nothing more by itself");
    let position = position_of(bench.player.rank);
    bench.retake(Motion::Play, position);
    bench.run_until(s(91));
    assert_eq!(bench.take_told(), [started(position)]);
    assert_eq!(bench.opened().len(), 2);
}

/// Refused at once, it says so without a beat; paused, only once resumed.
#[test]
fn a_refused_piece_says_so_when_it_should_play() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.event(StreamId(1), StreamEvent::Failed(BROKEN));
    bench.wake();
    assert_eq!(bench.take_told(), [Sounded::Failed(BROKEN)]);
    assert_eq!(bench.take_heard(), []);

    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.retake(Motion::Hold, s(0));
    bench.event(StreamId(1), StreamEvent::Failed(BROKEN));
    bench.run_until(s(9));
    assert_eq!(bench.take_told(), []);
    bench.retake(Motion::Play, s(0));
    bench.run_until(s(10));
    assert_eq!(bench.take_told(), [started(ms(0))], "tried again");
}

/// The program says where the piece ends, not its length as it is shown; a
/// piece without a frame is over at once.
#[test]
fn the_program_says_where_the_piece_ends() {
    for (frames, told) in [
        (430, vec![started(ms(0)), Sounded::Over]),
        (0, vec![Sounded::Over]),
    ] {
        let mut bench = Bench::new(cue(1, 300), &[(1, frames)]);
        bench.run_until(s(20));
        assert_eq!(bench.take_heard().len(), frames as usize);
        assert_eq!(bench.take_told(), told);
    }
}

/// A prepared piece that broke is heard as far as it came, its turn come.
#[test]
fn a_prepared_piece_that_broke_is_heard_too() {
    let first = Cue {
        next: Some(piece(2)),
        ..cue(1, 10)
    };
    let mut bench = Bench::new(first, &[(1, 500), (2, 3_000)]);
    bench.run_until(s(2));
    let stream = |bench: &Bench, id| {
        let mut open = bench.open.iter().filter(|(_, piece)| **piece == id);
        *open.next().unwrap().0
    };
    let second = stream(&bench, 2);
    bench.event(second, StreamEvent::Failed(CompanionFailure::Internal));
    bench.run_until(s(20));
    let _ = bench.take_heard();
    bench.follow(cue(2, 60));
    bench.run_alone_until(s(40));
    assert_eq!(bench.heard.first().unwrap().rank, 0);
    assert_eq!(bench.heard.len(), 500);
}

/// The session of the program is over before the voice task learns it, as when
/// the server stops: nothing to wake up for.
#[test]
fn a_program_that_left_is_not_asked_for_ever() {
    let mut bench = Bench::new(cue(1, 10), &[(1, 500)]);
    drop(std::mem::replace(
        &mut bench.asks,
        mpsc::unbounded_channel().1,
    ));
    bench.follow(cue(2, 10));
    assert_eq!(bench.player.deadline(&bench.desk), None);
}
