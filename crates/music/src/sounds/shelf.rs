//! Which sounds are kept, and for how long (F551). Pure: no file, no clock.
//!
//! A sound someone uses is never let go. Nobody using it any more, it goes at
//! once if its download is not worth finishing, a while later otherwise, or
//! sooner to make room, the oldest first.

use std::time::Duration;

use disvoice_protocol::VideoId;
use tokio::time::Instant;

/// Number of a sound on the shelf, never used twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SoundId(pub(super) u64);

/// How far its download is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// In progress.
    Downloading,
    /// Whole.
    Complete,
    /// Failed: only those who already listen to it finish what is there.
    Broken,
}

/// How a reader leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leave {
    /// The server does not need the piece any more.
    Closed,
    /// The connection was lost: the server can come back for the same place
    /// within a minute (F549).
    Lost,
}

/// Bounds of the shelf.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bounds {
    /// Most bytes, all sounds together.
    pub(super) bytes: u64,
    /// Time a whole sound is kept once nobody uses it.
    pub(super) keep: Duration,
    /// Time a download goes on after a lost connection.
    pub(super) linger: Duration,
}

/// No room, even without the sounds nobody uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Full;

/// Sound on the shelf; `T` is what the caller keeps with it.
#[derive(Debug)]
struct Kept<T> {
    id: SoundId,
    video: VideoId,
    phase: Phase,
    bytes: u64,
    readers: usize,
    /// When and how the last reader left; `None`: there is one.
    left: Option<(Instant, Leave)>,
    held: T,
}

impl<T> Kept<T> {
    /// When it has to go; `None` as long as someone uses it.
    fn deadline(&self, bounds: &Bounds) -> Option<Instant> {
        let (at, leave) = self.left?;
        let more = match (self.phase, leave) {
            (Phase::Complete, _) => bounds.keep,
            (Phase::Downloading, Leave::Lost) => bounds.linger,
            (Phase::Downloading, Leave::Closed) | (Phase::Broken, _) => Duration::ZERO,
        };
        Some(at + more)
    }
}

/// The sounds, in no particular order.
#[derive(Debug)]
pub(super) struct Shelf<T> {
    bounds: Bounds,
    next: u64,
    kept: Vec<Kept<T>>,
}

impl<T> Shelf<T> {
    pub(super) fn new(bounds: Bounds) -> Self {
        Self {
            bounds,
            next: 0,
            kept: Vec::new(),
        }
    }

    /// One more reader of the sound of this video, if it is there and good.
    pub(super) fn join(&mut self, video: &VideoId) -> Option<(SoundId, &T)> {
        let known = |kept: &&mut Kept<T>| kept.video == *video && kept.phase != Phase::Broken;
        let kept = self.kept.iter_mut().find(known)?;
        kept.readers += 1;
        kept.left = None;
        Some((kept.id, &kept.held))
    }

    /// Puts a sound to download, with one reader.
    pub(super) fn add(&mut self, video: &VideoId, held: T) -> SoundId {
        let id = SoundId(self.next);
        self.next += 1;
        self.kept.push(Kept {
            id,
            video: video.clone(),
            phase: Phase::Downloading,
            bytes: 0,
            readers: 1,
            left: None,
            held,
        });
        id
    }

    fn find(&mut self, id: SoundId) -> Option<&mut Kept<T>> {
        self.kept.iter_mut().find(|kept| kept.id == id)
    }

    /// One reader less.
    pub(super) fn leave(&mut self, id: SoundId, leave: Leave, now: Instant) {
        if let Some(kept) = self.find(id) {
            kept.readers = kept.readers.saturating_sub(1);
            if kept.readers == 0 {
                kept.left = Some((now, leave));
            }
        }
    }

    /// The download is over.
    pub(super) fn ended(&mut self, id: SoundId, phase: Phase) {
        if let Some(kept) = self.find(id) {
            kept.phase = phase;
        }
    }

    /// Counts `bytes` more for this sound, about to be written. Returns what
    /// has to be removed before. A sound already gone counts for nothing: its
    /// download is being stopped.
    pub(super) fn grow(&mut self, id: SoundId, bytes: u64) -> Result<Vec<T>, Full> {
        if self.find(id).is_none() {
            return Ok(Vec::new());
        }
        let used: u64 = self.kept.iter().map(|kept| kept.bytes).sum();
        let wanted = used.saturating_add(bytes);
        let missing = wanted.saturating_sub(self.bounds.bytes);
        let idle = |kept: &&Kept<T>| kept.phase == Phase::Complete && kept.left.is_some();
        let free: u64 = self.kept.iter().filter(idle).map(|kept| kept.bytes).sum();
        if missing > free {
            return Err(Full);
        }
        if let Some(kept) = self.find(id) {
            kept.bytes += bytes;
        }
        Ok(self.make_room(missing))
    }

    /// Lets go of whole sounds nobody uses, the oldest first, until `bytes`
    /// are free.
    pub(super) fn make_room(&mut self, bytes: u64) -> Vec<T> {
        let mut removed = Vec::new();
        let mut freed = 0;
        while freed < bytes {
            let idle = |(place, kept): (usize, &Kept<T>)| {
                let (at, _) = kept.left?;
                (kept.phase == Phase::Complete).then_some((at, place))
            };
            let Some((_, place)) = self.kept.iter().enumerate().filter_map(idle).min() else {
                break;
            };
            let kept = self.kept.swap_remove(place);
            freed += kept.bytes;
            removed.push(kept.held);
        }
        removed
    }

    /// Lets go of what has to go now.
    pub(super) fn due(&mut self, now: Instant) -> Vec<T> {
        let bounds = self.bounds;
        let due = |kept: &mut Kept<T>| kept.deadline(&bounds).is_some_and(|at| at <= now);
        self.kept
            .extract_if(.., due)
            .map(|kept| kept.held)
            .collect()
    }

    /// When something has to go next.
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        let deadlines = self.kept.iter();
        deadlines
            .filter_map(|kept| kept.deadline(&self.bounds))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEEP: Duration = Duration::from_secs(600);
    const LINGER: Duration = Duration::from_secs(60);

    fn shelf() -> Shelf<char> {
        Shelf::new(Bounds {
            bytes: 100,
            keep: KEEP,
            linger: LINGER,
        })
    }

    fn video(name: char) -> VideoId {
        VideoId::new(name.to_string().repeat(11)).unwrap()
    }

    /// A whole sound of `bytes`, with one reader.
    fn whole(shelf: &mut Shelf<char>, name: char, bytes: u64) -> SoundId {
        let id = shelf.add(&video(name), name);
        shelf.grow(id, bytes).unwrap();
        shelf.ended(id, Phase::Complete);
        id
    }

    #[test]
    fn a_whole_sound_goes_a_while_after_its_last_reader() {
        let (mut shelf, now) = (shelf(), Instant::now());
        let id = whole(&mut shelf, 'a', 10);
        assert!(shelf.join(&video('a')).is_some());
        shelf.leave(id, Leave::Closed, now);
        assert_eq!(shelf.next_deadline(), None);
        shelf.leave(id, Leave::Closed, now);
        assert_eq!(shelf.next_deadline(), Some(now + KEEP));
        assert!(shelf.due(now + KEEP - Duration::from_secs(1)).is_empty());
        // Used again, the time starts afresh.
        let (same, _) = shelf.join(&video('a')).unwrap();
        assert_eq!(same, id);
        assert!(shelf.due(now + 2 * KEEP).is_empty());
        shelf.leave(id, Leave::Lost, now + KEEP);
        assert_eq!(shelf.due(now + 2 * KEEP), ['a']);
        assert!(shelf.join(&video('a')).is_none());
    }

    #[test]
    fn a_download_nobody_wants_stops() {
        let (mut shelf, now) = (shelf(), Instant::now());
        let closed = shelf.add(&video('a'), 'a');
        let lost = shelf.add(&video('b'), 'b');
        let finished = shelf.add(&video('c'), 'c');
        shelf.leave(closed, Leave::Closed, now);
        shelf.leave(lost, Leave::Lost, now);
        shelf.leave(finished, Leave::Lost, now);
        assert_eq!(shelf.due(now), ['a']);
        shelf.ended(finished, Phase::Complete);
        assert_eq!(shelf.due(now + LINGER), ['b']);
        assert_eq!(shelf.due(now + KEEP), ['c']);
    }

    /// A broken sound serves those who have it, never a new one.
    #[test]
    fn a_broken_sound_is_not_given_again() {
        let (mut shelf, now) = (shelf(), Instant::now());
        let broken = shelf.add(&video('a'), 'a');
        shelf.ended(broken, Phase::Broken);
        assert!(shelf.join(&video('a')).is_none());
        let second = shelf.add(&video('a'), 'b');
        assert_ne!(broken, second);
        assert!(shelf.due(now + KEEP).is_empty());
        shelf.leave(broken, Leave::Lost, now);
        assert_eq!(shelf.due(now), ['a']);
        assert_eq!(shelf.join(&video('a')).unwrap().0, second);
    }

    /// F551: the bound holds, the oldest goes first, and what someone
    /// listens to never does.
    #[test]
    fn room_is_made_with_what_nobody_uses() {
        let (mut shelf, now) = (shelf(), Instant::now());
        let second = Duration::from_secs(1);
        let old = whole(&mut shelf, 'a', 30);
        let older = whole(&mut shelf, 'b', 30);
        let read = whole(&mut shelf, 'c', 30);
        shelf.leave(older, Leave::Closed, now);
        shelf.leave(old, Leave::Closed, now + second);
        let new = shelf.add(&video('d'), 'd');
        assert_eq!(shelf.grow(new, 10), Ok(vec![]));
        assert_eq!(shelf.grow(new, 1), Ok(vec!['b']));
        assert_eq!(shelf.grow(new, 29), Ok(vec![]));
        // Refused without anything lost.
        assert_eq!(shelf.grow(new, 31), Err(Full));
        assert_eq!(shelf.grow(new, 30), Ok(vec!['a']));
        assert_eq!(shelf.grow(new, 1), Err(Full));
        shelf.leave(read, Leave::Closed, now);
        assert_eq!(shelf.grow(new, 1), Ok(vec!['c']));
    }

    #[test]
    fn a_sound_already_gone_does_not_grow() {
        let (mut shelf, now) = (shelf(), Instant::now());
        let id = shelf.add(&video('a'), 'a');
        shelf.leave(id, Leave::Closed, now);
        assert_eq!(shelf.due(now), ['a']);
        assert_eq!(shelf.grow(id, 1_000), Ok(vec![]));
        shelf.leave(id, Leave::Closed, now);
        shelf.ended(id, Phase::Complete);
        assert_eq!(shelf.next_deadline(), None);
    }
}
