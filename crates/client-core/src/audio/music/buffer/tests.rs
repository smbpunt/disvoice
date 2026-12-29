use super::*;

/// The frame says its number.
fn packet(index: u64) -> Packet {
    index.to_be_bytes().as_slice().into()
}

/// What was heard, by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    Frame(u64),
    Jump(u64, u64),
    Missing,
    Ending,
    Silence,
}

fn number(packet: &Packet) -> u64 {
    u64::from_be_bytes(packet.as_ref().try_into().unwrap())
}

fn pop(buffer: &mut MusicBuffer) -> Heard {
    match buffer.pop() {
        Playout::Frame(packet) => Heard::Frame(number(&packet)),
        Playout::Jump(from, to) => Heard::Jump(number(&from), number(&to)),
        Playout::Missing => Heard::Missing,
        Playout::Ending => Heard::Ending,
        Playout::Silence => Heard::Silence,
    }
}

/// A 20 ms turn: these frames come, then one is played.
fn turn(buffer: &mut MusicBuffer, frames: &[u64]) -> Heard {
    for &index in frames {
        buffer.push(index, packet(index));
    }
    pop(buffer)
}

/// One frame per turn, one played per turn.
fn play(buffer: &mut MusicBuffer, frames: std::ops::Range<u64>) -> Vec<Heard> {
    frames.map(|index| turn(buffer, &[index])).collect()
}

/// Only silences and frames in order, without a hole: the first and the last.
fn whole(heard: &[Heard]) -> (u64, u64) {
    let frames: Vec<u64> = heard
        .iter()
        .filter_map(|heard| match heard {
            Heard::Frame(index) => Some(*index),
            Heard::Silence => None,
            Heard::Jump(..) | Heard::Missing | Heard::Ending => panic!("{heard:?}"),
        })
        .collect();
    for pair in frames.windows(2) {
        assert_eq!(pair[1], pair[0] + 1);
    }
    (*frames.first().unwrap(), *frames.last().unwrap())
}

/// F544: longer than a voice's, 100 ms ahead, then in order.
#[test]
fn the_playout_starts_100_ms_behind() {
    let mut buffer = MusicBuffer::new();
    let heard = play(&mut buffer, 500..520);
    assert_eq!(heard[..4], [Heard::Silence; 4]);
    assert_eq!(whole(&heard[4..]), (500, 515));
}

/// T222: the timestamp jumps after a pause. The end is played whole, then a
/// silence, then the new frames from the first, at their own pace.
#[test]
fn a_jump_after_a_pause_is_a_silence_neither_faster_nor_twice() {
    for pause in [10, 500, 180_000] {
        let mut buffer = MusicBuffer::new();
        let before = play(&mut buffer, 100..150);
        assert_eq!(whole(&before), (100, 145));
        let end: Vec<Heard> = (0..7).map(|_| pop(&mut buffer)).collect();
        assert_eq!(whole(&end[..4]), (146, 149));
        assert_eq!(end[4..], [Heard::Ending, Heard::Silence, Heard::Silence]);

        let back = 150 + pause;
        let after = play(&mut buffer, back..back + 1_500);
        assert_eq!(after[..4], [Heard::Silence; 4], "{pause}");
        assert_eq!(whole(&after[4..]), (back, back + 1_495), "{pause}");
    }
}

/// T218: up to 60 ms between two pieces, the playout goes on; the decoder fills
/// the hole.
#[test]
fn a_short_hole_is_filled_without_a_silence() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    let mut heard: Vec<Heard> = (0..3).map(|_| pop(&mut buffer)).collect();
    heard.extend(play(&mut buffer, 23..40));
    assert_eq!(heard[4..7], [Heard::Missing; 3]);
    assert_eq!(whole(&heard[..4]), (16, 19));
    assert_eq!(whole(&heard[7..]), (23, 35));
}

/// Longer than that, it is a silence, even though the frames after it are
/// there already: they are not brought forward.
#[test]
fn a_longer_hole_is_a_silence() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    let mut heard: Vec<Heard> = (0..4).map(|_| pop(&mut buffer)).collect();
    heard.extend(play(&mut buffer, 24..50));
    assert_eq!(whole(&heard[..4]), (16, 19));
    assert_eq!(heard[4], Heard::Ending);
    assert_eq!(heard[5..8], [Heard::Silence; 3]);
    assert_eq!(whole(&heard[8..]), (24, 45));
}

#[test]
fn lost_shuffled_and_repeated_frames_come_out_in_order() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    let mut heard = Vec::new();
    for frames in [
        &[22][..],
        &[21, 20],
        &[23, 23],
        &[],
        &[25, 15],
        &[26, 23],
        &[27],
        &[28],
    ] {
        heard.push(turn(&mut buffer, frames));
    }
    // 24 is lost; 15 was played already.
    let expected = (16..24).map(Heard::Frame).collect::<Vec<_>>();
    assert_eq!(heard, expected);
    assert_eq!(turn(&mut buffer, &[29]), Heard::Missing);
    assert_eq!(whole(&play(&mut buffer, 30..40)), (25, 34));
}

/// A frame later than the lead: the lead gets longer, up to 200 ms.
#[test]
fn late_frames_make_the_lead_longer_within_bounds() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    let mut next = 20;
    for expected in [7, 9, 10, 10] {
        // The network stops for 300 ms, then gives everything at once.
        let stopped: Vec<Heard> = (0..15).map(|_| pop(&mut buffer)).collect();
        assert_eq!(stopped.last(), Some(&Heard::Silence));
        let late: Vec<u64> = (next..next + 16).collect();
        next += 16;
        assert_eq!(turn(&mut buffer, &late), Heard::Frame(next - expected));
        whole(&play(&mut buffer, next..next + 50));
        next += 50;
    }
}

/// F544: a pause says nothing of the network.
#[test]
fn a_pause_does_not_make_the_lead_longer() {
    let mut buffer = MusicBuffer::new();
    for start in [0, 200, 400, 600] {
        let heard = play(&mut buffer, start..start + 50);
        assert_eq!(heard[4], Heard::Frame(start));
        while pop(&mut buffer) != Heard::Silence {}
    }
}

/// The speaker stops (machine asleep, output changed) while frames keep
/// coming: one jump, never a chase.
#[test]
fn a_stuck_speaker_makes_one_jump() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    for index in 20..60 {
        buffer.push(index, packet(index));
    }
    // 32 kept: the ones before are over.
    let mut heard = play(&mut buffer, 60..80);
    heard.retain(|heard| !matches!(heard, Heard::Silence | Heard::Ending));
    let jumps = heard
        .iter()
        .filter(|heard| matches!(heard, Heard::Jump(..)));
    assert!(jumps.count() <= 1, "{heard:?}");
    assert!(buffer.ahead().unwrap() <= MIN_LEAD, "{:?}", buffer.ahead());
    assert_eq!(heard.last(), Some(&Heard::Frame(75)));
}

/// The two clocks drift apart for hours (200 ppm here, a frame every 100 s):
/// one frame is dropped or made up now and then, and the lead stays in its
/// bounds.
#[test]
fn the_drift_of_the_clocks_costs_one_frame_now_and_then() {
    const TURNS: u64 = 720_000;
    const DRIFT: u64 = 5_000;
    for faster in [true, false] {
        let mut buffer = MusicBuffer::new();
        let (mut next, mut corrections) = (0, 0_u64);
        for turn in 0..TURNS {
            let due = match (turn % DRIFT == 0, faster) {
                (true, true) => 2,
                (true, false) => 0,
                (false, _) => 1,
            };
            for index in next..next + due {
                buffer.push(index, packet(index));
            }
            next += due;
            let heard = pop(&mut buffer);
            if turn < 10 {
                continue;
            }
            match heard {
                Heard::Frame(_) => {}
                Heard::Missing if !faster => corrections += 1,
                Heard::Jump(from, to) if faster && to == from + 1 => corrections += 1,
                other => panic!("turn {turn}, faster {faster}: {other:?}"),
            }
            assert!(buffer.ahead().unwrap() <= MIN_LEAD + 3);
        }
        let expected = TURNS / DRIFT;
        assert!(corrections.abs_diff(expected) <= 4, "{corrections}");
    }
}

/// A made-up frame lengthens the lead without losing the real one.
#[test]
fn a_lengthened_lead_loses_nothing() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 0..20);
    // Three turns without a frame: 2 frames ahead before each one played.
    for _ in 0..3 {
        pop(&mut buffer);
    }
    let heard = play(&mut buffer, 20..20 + 2 * u64::from(WINDOW));
    let made_up = heard.iter().filter(|heard| **heard == Heard::Missing);
    assert_eq!(made_up.count(), 1);
    let frames: Vec<Heard> = heard
        .into_iter()
        .filter(|heard| *heard != Heard::Missing)
        .collect();
    whole(&frames);
}

/// A frame or two still on their way when the channel was left are not music.
#[test]
fn less_than_the_lead_is_never_played() {
    let mut buffer = MusicBuffer::new();
    assert_eq!(turn(&mut buffer, &[100, 101]), Heard::Silence);
    let heard = play(&mut buffer, 130..150);
    assert_eq!(heard[..4], [Heard::Silence; 4]);
    assert_eq!(whole(&heard[4..]), (130, 145));
}

/// Another server, or the same one started again: its numbers go back.
#[test]
fn numbers_that_go_far_back_are_another_stream() {
    let mut buffer = MusicBuffer::new();
    play(&mut buffer, 10_000..10_050);
    let heard = play(&mut buffer, 3..30);
    assert_eq!(whole(&heard), (3, 25));
}

/// From a server up for months to one just started: a last frame of the old one
/// comes in before the first of the new one, or while it plays. Nothing of the
/// new one is lost nor late.
#[test]
fn a_frame_of_the_server_left_does_not_silence_the_next() {
    let mut buffer = MusicBuffer::new();
    buffer.push(4_000_000, packet(4_000_000));
    let heard = play(&mut buffer, 1_000..1_040);
    assert_eq!(whole(&heard), (1_000, 1_035));

    buffer.push(4_000_000, packet(4_000_000));
    let heard = play(&mut buffer, 1_040..1_080);
    assert_eq!(whole(&heard), (1_036, 1_075));
    assert_eq!(heard.len(), 40);
}

/// A flood is bounded.
#[test]
fn the_buffer_is_bounded() {
    let mut buffer = MusicBuffer::new();
    for index in 0..10_000 {
        buffer.push(index, packet(index));
    }
    assert_eq!(buffer.frames.len(), CAPACITY);
}
