//! The frames of a GIF playing, paced by the draws (F241): the next frame
//! is taken only once the one shown was drawn. A window that is not drawn
//! (hidden, covered) thus holds one frame and the one it replaced, never
//! more, however long the GIF plays.

/// The frame shown of a GIF, and whether a draw used it.
#[derive(Debug)]
pub struct Playback<F> {
    shown: Option<F>,
    drawn: bool,
}

impl<F> Default for Playback<F> {
    fn default() -> Self {
        Self {
            shown: None,
            drawn: false,
        }
    }
}

/// What became of a frame offered.
#[derive(Debug, PartialEq, Eq)]
pub enum Offered<F> {
    /// Shown; the frame it replaced, if any, is to release.
    Taken(Option<F>),
    /// The frame shown was not drawn yet: this one is handed back.
    Refused(F),
}

impl<F> Playback<F> {
    /// Does it take a next frame: nothing shown yet, or the frame shown
    /// was drawn? The player decodes the next one only then.
    pub fn wants_next(&self) -> bool {
        self.shown.is_none() || self.drawn
    }

    /// The next frame, taken only if [`Self::wants_next`].
    pub fn offer(&mut self, frame: F) -> Offered<F> {
        if !self.wants_next() {
            return Offered::Refused(frame);
        }
        self.drawn = false;
        Offered::Taken(self.shown.replace(frame))
    }

    /// The frame shown, for a draw: it counts as drawn.
    pub fn draw(&mut self) -> Option<&F> {
        self.drawn |= self.shown.is_some();
        self.shown.as_ref()
    }

    /// The frame shown, without drawing it.
    pub fn current(&self) -> Option<&F> {
        self.shown.as_ref()
    }

    /// The frame shown, to release.
    pub fn into_frame(self) -> Option<F> {
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::display::Retention;

    /// A window never drawn: a thousand frames offered, one taken. The
    /// frames waiting for release stay bounded whatever happens.
    #[test]
    fn frames_without_a_draw_are_not_kept() {
        let mut retention: Retention<&str, u32, ()> = Retention::default();
        let mut playback = Playback::default();
        assert_eq!(playback.offer(0), Offered::Taken(None));
        assert_eq!(playback.draw(), Some(&0));
        let mut refused = 0;
        for frame in 1..1_000 {
            match playback.offer(frame) {
                Offered::Taken(Some(former)) => retention.retire(former),
                Offered::Taken(None) => panic!("a frame was shown"),
                Offered::Refused(_) => refused += 1,
            }
        }
        assert_eq!(refused, 998);
        assert_eq!(playback.current(), Some(&1));
        assert!(!playback.wants_next());
        assert_eq!(retention.drain(), [0], "one frame waits for release");
    }

    /// Drawn each time, it plays every frame, each replaced one released.
    #[test]
    fn frames_drawn_play_one_after_the_other() {
        let mut playback = Playback::default();
        let mut released = Vec::new();
        for frame in 0..5 {
            match playback.offer(frame) {
                Offered::Taken(former) => released.extend(former),
                Offered::Refused(_) => panic!("drawn"),
            }
            assert_eq!(playback.draw(), Some(&frame));
        }
        assert_eq!(released, [0, 1, 2, 3]);
        assert_eq!(playback.into_frame(), Some(4));
    }
}
