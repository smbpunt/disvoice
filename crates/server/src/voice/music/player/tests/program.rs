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
    bench.lose();
    bench.run_until(s(25));
    bench.regain(None);
    bench.run_until(s(40));
    let heard = bench.take_heard();
    assert_regular(&heard);
    assert!(heard.iter().zip(0..).all(|(one, rank)| one.rank == rank));
    assert_eq!(bench.take_told(), [started(ms(0))]);
    assert_eq!(bench.opened().len(), 2);
    // Gone for longer than what is in advance: silent, until the next order.
    bench.lose();
    bench.run_until(s(100));
    assert_eq!(bench.take_told(), [Sounded::Cut]);
    let rank = bench.player.rank;
    assert_eq!(rank, 50 * 50, "all that was received");
    bench.regain(None);
    bench.run_until(s(101));
    assert_eq!((bench.take_told(), bench.opened().len()), (vec![], 2));
    bench.retake(Motion::Play, position_of(rank));
    bench.run_until(s(102));
    assert_eq!(bench.take_told(), [started(position_of(rank))]);
}

/// F549: without a program, a piece that loads or that comes next is cut at
/// once, a prepared one once it has played what is there.
#[test]
fn a_piece_that_cannot_be_asked_for_is_cut() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    bench.lose();
    assert_eq!(bench.take_told(), [Sounded::Cut]);
    let later = Cue {
        opens_at: s(1),
        ..cue(2, 300)
    };
    bench.follow(later);
    bench.wake();
    assert_eq!(bench.take_told(), [Sounded::Cut], "not a second later");
    assert_eq!(bench.player.deadline(&bench.desk), None);

    let first = Cue {
        next: Some(piece(2)),
        ..cue(1, 10)
    };
    let mut bench = Bench::new(first, &[(1, 500), (2, 3_000)]);
    bench.run_until(s(2));
    bench.lose();
    while bench.told.last().is_none_or(|told| told.2 != Sounded::Over) {
        bench.run_until(bench.now + ms(1));
    }
    bench.follow(cue(2, 60));
    bench.run_until(s(40));
    let told = [started(ms(0)), Sounded::Over, started(ms(0)), Sounded::Cut];
    assert_eq!(bench.take_told(), told);
    let heard = bench.take_heard();
    assert_regular(&heard);
    assert_eq!(heard.len(), 1_000, "both, without a silence in between");
}

/// F564: while YouTube refuses the address of the program, nothing new is
/// asked of it; what is open goes on, what was heard is asked again, and what
/// was refused is not. Once it is over, the next order asks.
#[test]
fn nothing_new_is_opened_during_a_refusal() {
    let lengths = [(1, 15_000), (2, 15_000)];
    let mut bench = Bench::new(cue(1, 300), &lengths);
    bench.run_until(s(20));
    bench.desk.refused(Some(s(100)));
    bench.run_until(s(40));
    assert_eq!(bench.take_told(), [started(ms(0))]);
    bench.regain(Some(s(100)));
    bench.run_until(s(60));
    assert_eq!((bench.take_told(), bench.opened().len()), (vec![], 2));
    assert_regular(&bench.take_heard());

    bench.follow(cue(2, 300));
    bench.run_until(s(61));
    assert_eq!(bench.take_told(), [Sounded::Cut]);
    let position = position_of(bench.player.rank);
    bench.retake(Motion::Play, position);
    bench.run_until(ms(99_990));
    assert_eq!(bench.take_told(), [Sounded::Cut]);
    assert_eq!(bench.opened().len(), 2, "never asked");
    bench.now = s(100);
    bench.retake(Motion::Play, position);
    bench.run_until(s(101));
    assert_eq!(bench.take_told(), [started(position)]);
    assert_eq!(bench.opened().len(), 3);
}

/// F549: a program that comes back is not asked for the next piece while
/// nothing plays: nobody resumed the music yet.
#[test]
fn a_prepared_piece_is_asked_again_only_with_the_music() {
    let first = Cue {
        next: Some(piece(2)),
        ..cue(1, 40)
    };
    let lengths = [(1, 2_000), (2, 3_000)];
    let mut bench = Bench::new(first, &lengths);
    bench.run_until(s(15));
    assert_eq!(bench.opened().len(), 2);
    bench.lose();
    bench.run_until(s(30));
    let _ = bench.take_told();
    bench.regain(None);
    bench.run_until(s(31));
    assert_eq!(bench.opened().len(), 2);
    let _ = bench.take_heard();
    bench.retake(Motion::Play, position_of(bench.player.rank));
    while bench.told.last().is_none_or(|told| told.2 != Sounded::Over) {
        bench.run_until(bench.now + ms(1));
    }
    assert_eq!(bench.opened().len(), 4, "before its turn");
    bench.follow(cue(2, 60));
    bench.run_until(bench.now + s(20));
    let heard = bench.take_heard();
    let from = heard.iter().position(|one| one.piece == 2).unwrap();
    let ranks = heard[from..].iter().map(|one| one.rank);
    assert!(
        from > 0 && ranks.eq(0..(heard.len() - from) as u32),
        "whole"
    );
    assert_regular(&heard);
    assert_eq!(bench.opened().len(), 4);
}

/// F544: another attempt opens the piece again, whatever became of the one
/// before: never answered, or without a frame.
#[test]
fn another_attempt_opens_the_piece_again() {
    let again = Cue {
        piece: Piece {
            attempt: 1,
            ..piece(1)
        },
        take: 1,
        motion: Motion::Hold,
        ..cue(1, 300)
    };
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000)]);
    // Taken by the program, and never answered.
    while bench.asks.try_recv().is_ok() {}
    bench.run_alone_until(s(330));
    bench.follow(again.clone());
    bench.answer();
    let closed = bench.asked.last();
    assert!(matches!(closed, Some(SoundAsk::Close { .. })), "{closed:?}");
    assert_eq!(bench.opened().len(), 0, "nobody resumed it");
    bench.retake(Motion::Play, ms(0));
    bench.run_until(s(332));
    assert_eq!(
        (bench.opened().len(), bench.take_told()),
        (1, vec![started(ms(0))])
    );

    let mut bench = Bench::new(cue(1, 300), &[(1, 0)]);
    bench.run_until(s(1));
    assert_eq!(bench.take_told(), [Sounded::Over]);
    bench.follow(again);
    bench.lengths.insert(1, 15_000);
    bench.retake(Motion::Play, ms(0));
    bench.run_until(s(3));
    assert_eq!(
        (bench.opened().len(), bench.take_told()),
        (2, vec![started(ms(0))])
    );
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
