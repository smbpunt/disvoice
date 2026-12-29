use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{BlockLength, MusicFrame};

use super::*;

const PIECE: StreamId = StreamId(7);

fn index(rank: u64) -> MusicFrameIndex {
    MusicFrameIndex::new(rank).unwrap()
}

/// Stereo CELT frames of 20 ms.
fn block(stream: StreamId, from: u64, count: usize) -> Said {
    let frame = MusicFrame::new(vec![0xFC, 1, 2]).unwrap();
    Said::Block(MusicBlock::new(stream, index(from), vec![frame; count]).unwrap())
}

fn open(streams: &mut Streams, stream: StreamId) {
    let video = VideoId::new("dQw4w9WgXcQ").unwrap();
    let _ = streams.ask(SoundAsk::Open { stream, video });
}

fn read(streams: &mut Streams, from: u64, count: u64) {
    let _ = streams.ask(SoundAsk::Read {
        stream: PIECE,
        from: index(from),
        count: BlockLength::new(count).unwrap(),
    });
}

/// A piece whose first second is asked for.
fn asked() -> Streams {
    let mut streams = Streams::default();
    open(&mut streams, PIECE);
    read(&mut streams, 0, 50);
    streams
}

fn received(heard: Result<Worth, Unasked>) -> Option<(u32, usize)> {
    match heard {
        Ok(Worth::News(StreamEvent::Frames { from, frames })) => Some((from, frames.len())),
        Ok(_) | Err(_) => None,
    }
}

/// F547: a block is taken once, where it was asked for, and no longer than
/// that.
#[test]
fn only_the_frames_asked_for_are_taken() {
    let mut streams = asked();
    assert_eq!(streams.hear(PIECE, block(PIECE, 50, 1)), Err(Unasked));
    assert_eq!(streams.hear(PIECE, block(PIECE, 1, 49)), Err(Unasked));
    assert_eq!(streams.hear(PIECE, Said::Opened), Ok(Worth::Known));
    assert_eq!(
        received(streams.hear(PIECE, block(PIECE, 0, 50))),
        Some((0, 50))
    );
    assert_eq!(streams.hear(PIECE, block(PIECE, 0, 50)), Err(Unasked));
    read(&mut streams, 50, 10);
    assert_eq!(streams.hear(PIECE, block(PIECE, 50, 11)), Err(Unasked));
    assert_eq!(
        received(streams.hear(PIECE, block(PIECE, 50, 10))),
        Some((50, 10))
    );
    assert_eq!(streams.hear(PIECE, Said::Opened), Err(Unasked), "twice");
}

/// A read is answered in one or several blocks, in order; the end of the piece
/// leaves nothing more to receive.
#[test]
fn a_read_is_answered_in_several_blocks() {
    let mut streams = asked();
    for (from, count) in [(0, 30), (30, 15)] {
        let heard = streams.hear(PIECE, block(PIECE, from, count));
        assert_eq!(received(heard), Some((from as u32, count)));
    }
    assert_eq!(streams.hear(PIECE, block(PIECE, 45, 6)), Err(Unasked));
    assert_eq!(streams.hear(PIECE, block(PIECE, 30, 5)), Err(Unasked));
    let end = streams.hear(PIECE, Said::End(index(45)));
    assert_eq!(end, Ok(Worth::News(StreamEvent::End { frames: 45 })));
    assert_eq!(streams.hear(PIECE, block(PIECE, 45, 1)), Err(Unasked));
}

/// F547: a piece never opened is nobody's; one closed meanwhile is only late.
#[test]
fn a_closed_piece_is_late_and_an_unknown_one_unasked() {
    let mut streams = asked();
    let other = |stream| (stream, block(stream, 0, 50));
    for (stream, said) in [other(StreamId(6)), other(StreamId(8))] {
        assert_eq!(streams.hear(stream, said), Err(Unasked));
    }
    let _ = streams.ask(SoundAsk::Close { stream: PIECE });
    open(&mut streams, StreamId(8));
    assert_eq!(streams.hear(PIECE, block(PIECE, 0, 50)), Ok(Worth::Late));
    assert_eq!(streams.hear(PIECE, Said::End(index(0))), Ok(Worth::Late));
    assert_eq!(streams.hear(StreamId(6), Said::Opened), Err(Unasked));
}

/// The end is said by the program, within what was asked for, and once per
/// read: several of them may reach it.
#[test]
fn the_end_is_within_what_was_asked_and_never_changes() {
    let mut streams = asked();
    assert_eq!(streams.hear(PIECE, Said::End(index(51))), Err(Unasked));
    read(&mut streams, 50, 50);
    assert_eq!(
        received(streams.hear(PIECE, block(PIECE, 0, 40))),
        Some((0, 40))
    );
    let end = Ok(Worth::News(StreamEvent::End { frames: 40 }));
    assert_eq!(streams.hear(PIECE, Said::End(index(40))), end);
    assert_eq!(streams.hear(PIECE, block(PIECE, 50, 50)), Err(Unasked));
    assert_eq!(streams.hear(PIECE, Said::End(index(41))), Err(Unasked));
    assert_eq!(streams.hear(PIECE, Said::End(index(40))), end);
    assert_eq!(streams.hear(PIECE, Said::End(index(40))), Err(Unasked));
}

/// A piece that failed is no longer open.
#[test]
fn a_failure_is_the_last_word() {
    let mut streams = asked();
    let reason = CompanionFailure::Internal;
    let failed = Ok(Worth::News(StreamEvent::Failed(reason)));
    assert_eq!(streams.hear(PIECE, Said::Failed(reason)), failed);
    assert_eq!(streams.hear(PIECE, block(PIECE, 0, 50)), Ok(Worth::Late));
}
