//! Buffer of the music (F544): longer than those of the voices, since nobody
//! waits for an answer. Pure type: it is told when a frame comes and when one
//! is to be played.
//!
//! Frames are filed by number (RTP timestamp / 960). The number follows the
//! time of the channel, silences included: a jump forward is a silence, after
//! which the playout starts again with its whole lead; nothing is played faster
//! to make up for it. The lead starts at 100 ms and goes up to 200 ms when
//! frames come too late; it stays there until the channel is left, since the
//! music loses nothing by it.
//!
//! The clock of the server and that of the sound card drift apart: every
//! [`WINDOW`] frames, a lead that stayed too long gives way by one frame, one
//! that got too short is made longer by one.

use std::collections::BTreeMap;
use std::sync::Arc;

/// Encoded frame.
type Packet = Arc<[u8]>;

/// Lead gathered before anything is played, in frames: 100 ms, up to 200 ms.
const MIN_LEAD: u64 = 5;
const MAX_LEAD: u64 = 10;

/// What a late frame adds to the lead.
const LATE_STEP: u64 = 2;

/// Lead beyond which the playout stopped for a while (speaker stuck, machine
/// asleep): what is late is left out at once.
const TOO_LATE: u64 = 15;

/// Frames kept at most (640 ms).
const CAPACITY: usize = 32;

/// Longest hole filled by the decoder, 60 ms; beyond, it is a silence.
const HOLE: u64 = 3;

/// How far back a frame is a late one; further, it is another stream (another
/// server, a server started again). The same goes for a frame this far ahead of
/// the next ones: a last one of the server just left, come in after the change.
const RESTART: u64 = 50;

/// Frames over which the lead is judged (20 s).
const WINDOW: u32 = 1_000;

/// Least lead left after a frame before it is made longer.
const SHORT: u64 = 1;

/// What to play during the next 20 ms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Playout {
    /// A received frame.
    Frame(Packet),
    /// Both of these frames in the time of one, going from the first to the
    /// second; those in between are left out.
    Jump(Packet, Packet),
    /// A frame the decoder makes up.
    Missing,
    /// Nothing after this: a last frame that the decoder makes up, to fade out.
    Ending,
    /// Nothing.
    Silence,
}

/// The lead since the last time it was judged.
#[derive(Debug, Clone, Copy)]
struct Watch {
    frames: u32,
    least: u64,
}

impl Watch {
    const NEW: Self = Self {
        frames: 0,
        least: u64::MAX,
    };
}

/// Buffer of the music of a channel.
#[derive(Debug)]
pub(super) struct MusicBuffer {
    frames: BTreeMap<u64, Packet>,
    /// Next frame to play; `None`: the lead is being gathered.
    next: Option<u64>,
    /// The frames before this one are over.
    floor: Option<u64>,
    /// Frames to gather before the playout starts.
    lead: u64,
    /// The playout ran out of frames: the next one says why.
    dry: bool,
    watch: Watch,
}

impl MusicBuffer {
    pub(super) fn new() -> Self {
        Self {
            frames: BTreeMap::new(),
            next: None,
            floor: None,
            lead: MIN_LEAD,
            dry: false,
            watch: Watch::NEW,
        }
    }

    /// Files a received frame; one that comes too late, or twice, is ignored.
    pub(super) fn push(&mut self, index: u64, packet: Packet) {
        if self.floor >= Some(index + RESTART) {
            *self = Self::new();
        }
        if let Some(floor) = self.floor {
            self.came_late(index, floor);
            if index < floor {
                return;
            }
        }
        // Not of this stream: the playout would wait for what follows them.
        self.frames.split_off(&(index + RESTART));
        self.frames.entry(index).or_insert(packet);
        if self.frames.len() > CAPACITY {
            self.frames.pop_first();
        }
    }

    /// Ran out of frames: if this one follows, it was late, and the next ones
    /// will be too; if it is further, there was nothing to play.
    fn came_late(&mut self, index: u64, floor: u64) {
        if std::mem::take(&mut self.dry) && index <= floor + HOLE {
            self.lead = (self.lead + LATE_STEP).min(MAX_LEAD);
        }
    }

    /// What to play now, called every 20 ms.
    pub(super) fn pop(&mut self) -> Playout {
        let Some(next) = self.next.or_else(|| self.start()) else {
            return Playout::Silence;
        };
        if let Some(packet) = self.frames.remove(&next) {
            self.goes_to(next + 1);
            return self.keep_up(packet);
        }
        match self.frames.first_key_value() {
            Some((first, _)) if first - next <= HOLE => {
                self.goes_to(next + 1);
                Playout::Missing
            }
            following => {
                self.dry = following.is_none();
                self.next = None;
                self.watch = Watch::NEW;
                Playout::Ending
            }
        }
    }

    fn goes_to(&mut self, next: u64) {
        self.next = Some(next);
        self.floor = Some(next);
    }

    /// Starts with exactly the lead: what is older would only add delay. Less
    /// than the lead is never played: a frame or two that were on their way
    /// when the channel was left.
    fn start(&mut self) -> Option<u64> {
        let last = *self.frames.last_key_value()?.0;
        let first = (last + 1).checked_sub(self.lead)?;
        self.frames.contains_key(&first).then(|| {
            self.frames = self.frames.split_off(&first);
            first
        })
    }

    /// After `packet`, taken out: judges the lead that is left.
    fn keep_up(&mut self, packet: Packet) -> Playout {
        let (Some(next), Some(ahead)) = (self.next, self.ahead()) else {
            return Playout::Frame(packet);
        };
        if ahead >= TOO_LATE {
            return self.jump(packet, next + ahead - self.lead);
        }
        self.watch.frames += 1;
        self.watch.least = self.watch.least.min(ahead);
        if self.watch.frames < WINDOW {
            return Playout::Frame(packet);
        }
        let least = std::mem::replace(&mut self.watch, Watch::NEW).least;
        if least <= SHORT {
            // The same frame is played after the made-up one.
            self.frames.insert(next - 1, packet);
            self.goes_to(next - 1);
            return Playout::Missing;
        }
        if least > self.lead {
            return self.jump(packet, next);
        }
        Playout::Frame(packet)
    }

    /// Goes from `packet` to the frame `to`, if it is there.
    fn jump(&mut self, packet: Packet, to: u64) -> Playout {
        let Some(landing) = self.frames.remove(&to) else {
            return Playout::Frame(packet);
        };
        self.frames = self.frames.split_off(&to);
        self.goes_to(to + 1);
        self.watch = Watch::NEW;
        Playout::Jump(packet, landing)
    }

    /// Frames received ahead of the playout, holes included.
    fn ahead(&self) -> Option<u64> {
        let last = self.frames.last_key_value().map(|(last, _)| last + 1);
        self.next.map(|next| last.unwrap_or(next).max(next) - next)
    }
}

#[cfg(test)]
mod tests;
