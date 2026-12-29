//! What is asked of the program, and when, as the orders come.

use super::*;

/// F544: a piece that comes after one that was skipped waits for its time; one
/// already prepared does not.
#[test]
fn a_piece_is_opened_only_when_it_may_be() {
    let mut bench = Bench::new(cue(1, 300), &[(1, 15_000), (2, 15_000), (3, 15_000)]);
    bench.run_until(s(5));
    bench.follow(Cue {
        opens_at: s(6),
        next: Some(piece(3)),
        ..cue(2, 300)
    });
    // Ten more are skipped meanwhile, each before its time.
    bench.run_until(ms(5_990));
    assert_eq!(bench.opened(), ["video-00001"]);
    bench.follow(Cue {
        opens_at: ms(6_990),
        ..cue(3, 300)
    });
    bench.run_until(ms(6_980));
    assert_eq!(bench.opened(), ["video-00001"]);
    bench.run_until(ms(7_100));
    assert_eq!(bench.opened(), ["video-00001", "video-00003"]);
    assert_eq!(bench.open.len(), 1, "the first one is closed");
    assert_eq!(bench.heard.last().unwrap().piece, 3);
}

/// F544: only the piece that comes next is prepared; it is closed when it no
/// longer does.
#[test]
fn a_prepared_piece_follows_the_queue() {
    let lengths = [(1, 1_000), (2, 1_000), (3, 1_000)];
    let mut bench = Bench::new(cue(1, 20), &lengths);
    bench.run_until(s(1));
    let next = |id| Cue {
        next: Some(piece(id)),
        ..cue(1, 20)
    };
    bench.follow(next(2));
    bench.run_until(s(2));
    bench.follow(next(3));
    bench.run_until(s(3));
    let videos = ["video-00001", "video-00002", "video-00003"];
    assert_eq!(bench.opened(), videos);
    let mut open: Vec<_> = bench.open.values().copied().collect();
    open.sort();
    assert_eq!(open, [1, 3]);
    // The order did not start again: nothing was cut.
    assert_eq!(bench.take_told(), [started(ms(0))]);
    assert_regular(&bench.heard);
    // A skip plays it at once, whatever the wait.
    bench.follow(Cue {
        opens_at: s(4),
        ..cue(3, 20)
    });
    bench.run_until(ms(3_040));
    assert_eq!(bench.heard.last().unwrap().piece, 3);
}

/// Paused before it was opened, a piece is not asked for.
#[test]
fn a_piece_on_hold_asks_nothing() {
    let held = Cue {
        motion: Motion::Hold,
        ..cue(1, 300)
    };
    let mut bench = Bench::new(held, &[(1, 15_000)]);
    bench.run_until(s(60));
    assert_eq!(bench.asked, []);
    bench.retake(Motion::Play, s(0));
    bench.run_until(s(61));
    assert_eq!(bench.take_told(), [started(ms(0))]);
}

/// Jumps leave reads that nobody wants in the program, which keeps 128 of
/// them: the piece is opened again before, however short they are. The program
/// does not answer: the sound is not downloaded yet.
#[test]
fn a_hundred_jumps_do_not_fill_the_program() {
    for step in [10, 37] {
        let mut bench = Bench::new(cue(1, 4000), &[(1, 200_000)]);
        let mut waiting: HashMap<StreamId, usize> = HashMap::new();
        for jump in 1..=100 {
            bench.retake(Motion::Play, s(step * jump));
            while let Ok(ask) = bench.asks.try_recv() {
                match ask {
                    SoundAsk::Open { stream, .. } => {
                        waiting.insert(stream, 0);
                    }
                    SoundAsk::Read { stream, .. } => *waiting.get_mut(&stream).unwrap() += 1,
                    SoundAsk::Close { stream } => {
                        waiting.remove(&stream).unwrap();
                    }
                }
            }
            assert_eq!(waiting.len(), 1);
            assert!(waiting.values().all(|reads| *reads <= 128), "{waiting:?}");
        }
        // What the last one asked for is all there is to hear.
        let stream = *waiting.keys().next().unwrap();
        bench.open.insert(stream, 1);
        for block in 0..10 {
            bench.send(stream, 100 * step as u32 * 50 + block * 50, 50);
        }
        bench.run_until(bench.now + s(1));
        assert_eq!(bench.heard[0].rank, 100 * step as u32 * 50);
    }
}

/// The program answers the jumps: the piece is opened once.
#[test]
fn a_jump_that_is_answered_opens_nothing() {
    let mut bench = Bench::new(cue(1, 4000), &[(1, 200_000)]);
    for jump in 1..=100 {
        bench.retake(Motion::Play, s(37 * jump));
        bench.answer();
    }
    assert_eq!(bench.opened(), ["video-00001"]);
}

/// The queue changes ten times while its next piece is prepared: one piece a
/// second is asked of YouTube, not ten.
#[test]
fn a_queue_that_changes_does_not_open_every_piece() {
    let lengths: Vec<_> = (1..=20).map(|id| (id, 1_000)).collect();
    let next = |id| Cue {
        next: Some(piece(id)),
        ..cue(1, 20)
    };
    let mut bench = Bench::new(next(2), &lengths);
    bench.run_until(s(5));
    assert_eq!(bench.opened(), ["video-00001", "video-00002"]);
    for id in 3..=12 {
        bench.follow(next(id));
        bench.run_until(bench.now + ms(40));
    }
    assert_eq!(bench.opened().len(), 3);
    bench.run_until(s(7));
    assert_eq!(bench.opened().len(), 4);
    assert_eq!(bench.opened().last(), Some(&"video-00012"));
}

/// The end of the music closes everything it opened.
#[test]
fn the_end_closes_every_piece() {
    let mut bench = Bench::new(
        Cue {
            next: Some(piece(2)),
            ..cue(1, 20)
        },
        &[(1, 1_000), (2, 1_000)],
    );
    bench.run_until(s(5));
    assert_eq!(bench.open.len(), 2);
    let Bench {
        player,
        desk,
        mut asks,
        ..
    } = bench;
    player.end(&desk);
    let closed = std::iter::from_fn(|| asks.try_recv().ok());
    assert!(closed.eq([1, 2].map(|id| SoundAsk::Close {
        stream: StreamId(id),
    })));
}
