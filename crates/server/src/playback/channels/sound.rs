//! The music of the channels and the voice task, which plays it: its orders
//! follow from the queues, whatever changed them.

use std::collections::BTreeMap;

use disvoice_protocol::ChannelId;

use super::Playbacks;
use crate::playback::handle::Deck;
use crate::voice::{Cue, SoundReport};

impl Playbacks {
    /// Orders for the voice task since the last call; `None`: nothing is left
    /// to play there.
    pub(in crate::playback) fn take_cues(&mut self) -> Vec<(ChannelId, Option<Cue>)> {
        let queues = self.queues.iter();
        let cues: BTreeMap<ChannelId, Cue> = queues
            .filter_map(|(deck, queue)| Some((deck.channel, queue.cue()?)))
            .collect();
        let over = self
            .cues
            .keys()
            .filter(|channel| !cues.contains_key(channel));
        let mut orders: Vec<_> = over.map(|channel| (*channel, None)).collect();
        let new = cues
            .iter()
            .filter(|(channel, cue)| self.cues.get(channel) != Some(cue));
        orders.extend(new.map(|(channel, cue)| (*channel, Some(cue.clone()))));
        self.cues = cues;
        orders
    }

    /// What the voice task says of the music of a channel.
    pub(in crate::playback) fn sounded(&mut self, report: SoundReport) {
        let (deck, supply) = (Deck::music(report.channel), self.supply);
        self.change(deck, |queue| {
            queue.sounded(report.id, (report.what, report.at), supply)
        });
    }
}
