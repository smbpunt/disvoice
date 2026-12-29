//! What the music program can give, for the music of every channel (F549,
//! F564): a loss or a refusal is that of the whole server.

use std::time::Duration;

use disvoice_protocol::{PlaybackCount, PlaybackMedia};

use super::Playbacks;
use crate::music::sound::Supply;
use crate::playback::handle::Deck;
use crate::playback::model::{Outcome, Queue};

/// Without a program for this long, the music is given up.
const LONG_LOSS: Duration = Duration::from_secs(10 * 60);

impl Playbacks {
    /// The program gives this from `now` on.
    pub(in crate::playback) fn supplied(&mut self, supply: Supply, now: Duration) {
        self.supply = supply;
        for deck in self.music() {
            self.change(deck, |queue| queue.supplied(supply, now));
        }
    }

    /// When the program gives something else without a word: the end of a
    /// refusal, or that of the patience for one that is away.
    pub(super) fn supply_deadline(&self) -> Option<Duration> {
        match self.supply {
            Supply::Absent { since } => (!self.music().is_empty()).then(|| since + LONG_LOSS),
            Supply::There { refused_until } => refused_until,
        }
    }

    /// This deadline is reached.
    pub(super) fn supply_due(&mut self, at: Duration) {
        match self.supply {
            Supply::Absent { .. } => self.give_music_up(),
            Supply::There { .. } => {
                let refused_until = None;
                self.supplied(Supply::There { refused_until }, at);
            }
        }
    }

    /// All the music goes at once, with a single notice in each channel.
    fn give_music_up(&mut self) {
        for deck in self.music() {
            let removed = self.queues.get(&deck).map_or(0, |queue| {
                let entries = queue.entries().count();
                u64::try_from(entries).unwrap_or(u64::MAX)
            });
            self.change(deck, |_: &mut Queue| Outcome::Over);
            // Never empty, nor longer than the bound of the type.
            let removed = PlaybackCount::new(removed);
            let stopped = removed.map(|removed| (deck.channel, removed));
            self.untold.stopped.extend(stopped);
        }
    }

    /// Where there is music.
    fn music(&self) -> Vec<Deck> {
        let decks = self.decks().into_iter();
        decks
            .filter(|deck| deck.media == PlaybackMedia::Music)
            .collect()
    }
}
