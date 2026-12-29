//! Frames of a piece kept around what is heard, pure logic: ten seconds in
//! advance, asked for by blocks of one, and one second behind.

use std::collections::VecDeque;

use disvoice_protocol::{MAX_MUSIC_FRAMES, MUSIC_BLOCK_FRAMES};

use crate::music::sound::Frame;

/// Frames asked for at once.
const BLOCK: u32 = MUSIC_BLOCK_FRAMES as u32;

/// Frames asked for in advance: what plays on when the program is lost.
const AHEAD: u32 = 10 * BLOCK;

/// Frames kept behind: whoever pauses or resumes says where they are, which is
/// a little late.
const BEHIND: u32 = BLOCK;

/// Frames needed to start: the first block.
const ENOUGH: u32 = BLOCK;

/// Frames of a piece, by their rank.
#[derive(Debug)]
pub(super) struct Advance {
    /// Rank of the first one kept.
    from: u32,
    /// All those asked for from there on; `None`: not received yet.
    frames: VecDeque<Option<Frame>>,
    /// Number of frames of the piece, once the program said it.
    end: Option<u32>,
}

impl Advance {
    /// Nothing is asked for yet.
    pub(super) fn starting(at: u32) -> Self {
        Self {
            from: at,
            frames: VecDeque::new(),
            end: None,
        }
    }

    /// Rank after the last frame asked for.
    fn asked(&self) -> u32 {
        self.from + self.frames.len() as u32
    }

    /// Number of frames of the piece, once it is known.
    pub(super) fn end(&self) -> Option<u32> {
        self.end
    }

    /// Is there nothing to hear from this rank on?
    pub(super) fn is_over(&self, rank: u32) -> bool {
        self.end.is_some_and(|end| rank >= end)
    }

    /// Goes there; elsewhere, what was kept and asked for is of no use.
    pub(super) fn go_to(&mut self, rank: u32) {
        if !(self.from..=self.asked()).contains(&rank) {
            self.from = rank;
            self.frames.clear();
        }
    }

    /// Next block to ask for, noted as such: its first frame, its length.
    pub(super) fn next_read(&mut self, heard: u32) -> Option<(u32, u32)> {
        let asked = self.asked();
        let last = self.end.unwrap_or(MAX_MUSIC_FRAMES as u32);
        if asked + BLOCK > heard + AHEAD || asked >= last {
            return None;
        }
        let count = BLOCK.min(last - asked);
        let missing = std::iter::repeat_with(|| None);
        self.frames.extend(missing.take(count as usize));
        Some((asked, count))
    }

    /// Keeps the frames received that are still of use.
    pub(super) fn receive(&mut self, from: u32, frames: Vec<Frame>) {
        for (rank, frame) in (from..).zip(frames) {
            if let Some(place) = self.place(rank) {
                self.frames[place] = Some(frame);
            }
        }
    }

    /// The program says where the piece ends.
    pub(super) fn ends(&mut self, end: u32) {
        self.end = Some(end);
        self.frames.truncate(end.saturating_sub(self.from) as usize);
    }

    /// The frame of this rank, if it is there.
    pub(super) fn frame(&self, rank: u32) -> Option<&Frame> {
        self.frames.get(self.place(rank)?)?.as_ref()
    }

    /// Is there enough to start from this rank?
    pub(super) fn is_ready(&self, rank: u32) -> bool {
        (rank..rank + ENOUGH).all(|rank| self.is_over(rank) || self.frame(rank).is_some())
    }

    /// Forgets what is too far behind this rank.
    pub(super) fn heard(&mut self, rank: u32) {
        while self.from + BEHIND < rank && self.frames.pop_front().is_some() {
            self.from += 1;
        }
    }

    /// What was asked for and not received will not come: only the frames in
    /// one piece around this rank are kept, the rest is to be asked again.
    pub(super) fn lose_missing(&mut self, rank: u32) {
        let here = (rank.saturating_sub(self.from) as usize).min(self.frames.len());
        let missing = |frame: &Option<Frame>| frame.is_none();
        let after = self.frames.iter().skip(here).position(missing);
        if let Some(after) = after {
            self.frames.truncate(here + after);
        }
        let before = self.frames.iter().take(here).rposition(missing);
        if let Some(before) = before {
            self.frames.drain(..=before);
            self.from += before as u32 + 1;
        }
    }

    fn place(&self, rank: u32) -> Option<usize> {
        let place = rank.checked_sub(self.from)? as usize;
        (place < self.frames.len()).then_some(place)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::companion::MusicFrame;

    use super::*;

    fn frames(count: usize) -> Vec<Frame> {
        let frame = Frame::from(MusicFrame::new(vec![0xFC, 7]).unwrap());
        vec![frame; count]
    }

    fn reads(advance: &mut Advance, heard: u32) -> Vec<(u32, u32)> {
        std::iter::from_fn(|| advance.next_read(heard)).collect()
    }

    /// Ten seconds in advance, then a block for each one heard.
    #[test]
    fn ten_seconds_are_asked_in_advance_by_whole_blocks() {
        let mut advance = Advance::starting(100);
        let first: Vec<_> = (0..10).map(|block| (100 + block * 50, 50)).collect();
        assert_eq!(reads(&mut advance, 100), first);
        assert_eq!(reads(&mut advance, 149), []);
        assert_eq!(reads(&mut advance, 150), [(600, 50)]);
        assert!(!advance.is_ready(100));
        advance.receive(100, frames(50));
        assert!(advance.is_ready(100) && !advance.is_ready(101));
    }

    /// The end is where the program says: nothing is asked beyond, and less
    /// than a second is enough there.
    #[test]
    fn nothing_is_asked_beyond_the_end() {
        let mut advance = Advance::starting(0);
        assert_eq!(reads(&mut advance, 0).len(), 10);
        advance.receive(0, frames(50));
        advance.receive(50, frames(20));
        advance.ends(70);
        assert!(advance.is_ready(60) && advance.is_over(70) && !advance.is_over(69));
        assert_eq!(reads(&mut advance, 60), []);
        advance.go_to(300);
        assert!(advance.frame(60).is_none(), "beyond: nothing is kept");
        advance.go_to(0);
        assert_eq!(reads(&mut advance, 0), [(0, 50), (50, 20)]);
    }

    /// One second is kept behind; the piece asked for until its longest
    /// length, whatever happens.
    #[test]
    fn a_second_is_kept_behind() {
        let mut advance = Advance::starting(0);
        let _ = reads(&mut advance, 0);
        advance.receive(0, frames(500));
        advance.heard(200);
        assert!(advance.frame(149).is_none() && advance.frame(150).is_some());
        advance.go_to(150);
        assert!(advance.frame(150).is_some());
        advance.go_to(149);
        assert!(advance.frame(150).is_none());
        let last = MAX_MUSIC_FRAMES as u32;
        let mut advance = Advance::starting(last - 60);
        assert_eq!(
            reads(&mut advance, last - 60),
            [(last - 60, 50), (last - 10, 10)]
        );
    }

    /// The program is lost: what is there around the ear stays, and only the
    /// rest is asked again.
    #[test]
    fn a_loss_keeps_what_is_there() {
        let mut advance = Advance::starting(0);
        let _ = reads(&mut advance, 0);
        advance.receive(0, frames(20));
        advance.receive(50, frames(150));
        advance.receive(250, frames(50));
        advance.lose_missing(120);
        assert!(advance.frame(49).is_none() && advance.frame(50).is_some());
        assert!(advance.frame(199).is_some());
        assert_eq!(reads(&mut advance, 120)[0], (200, 50));
    }
}
