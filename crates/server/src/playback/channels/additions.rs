//! What is launched enters the queues: entries already found, judged once more
//! as they enter, one alone or those of a playlist (F519, F563).

use std::time::Duration;

use disvoice_protocol::{PlaybackCount, PlaybackEntryId, PlaybackNote, PlaylistNote, QueuePlace};

use super::{AddRefusal, Playbacks};
use crate::playback::entry::{Entry, Trace};
use crate::playback::handle::{Added, Addition, NewEntry};
use crate::playback::model::{Outcome, Queue, QueueFull};
use crate::playback::notes::{NoteOrder, NoteOrigin};

impl Playbacks {
    /// Adds these entries until the first that the queue does not take (F519);
    /// refused if it is the very first. A playlist leaves its note at once,
    /// which says how many were added (F563).
    pub(in crate::playback) fn add_all(
        &mut self,
        addition: Addition,
        now: Duration,
    ) -> Result<Added, AddRefusal> {
        let Addition { entries, playlist } = addition;
        let first = entries.first().ok_or(QueueFull)?;
        let (deck, origin) = (first.deck, origin(first));
        let requester = first.requester.user_id;
        self.rights.may_launch(requester, deck.channel)?;
        let launch = self.next_id()?;
        let together = playlist.is_some().then_some(launch);
        let mut places = Vec::with_capacity(entries.len());
        for entry in entries {
            match self.place(entry, together, now) {
                Ok(place) => places.push(place),
                Err(refusal) if places.is_empty() => return Err(refusal),
                Err(_) => break,
            }
        }
        let position = *places.first().ok_or(QueueFull)?;
        let count = PlaybackCount::new(places.len() as u64).map_err(|_| QueueFull)?;
        if let Some(playlist) = playlist {
            let note = PlaybackNote::Playlist(PlaylistNote {
                media: deck.media,
                playlist_id: playlist.id,
                title: playlist.title,
                added: count,
            });
            let order = NoteOrder::Leave {
                launch,
                origin,
                note,
            };
            self.untold.notes.push((deck, order));
        }
        Ok(Added { position, count })
    }

    /// Adds an entry at the end of its queue; its place there. `playlist`: the
    /// first entry of its playlist, whose note is the only one.
    pub(super) fn place(
        &mut self,
        new: NewEntry,
        playlist: Option<PlaybackEntryId>,
        now: Duration,
    ) -> Result<QueuePlace, AddRefusal> {
        let deck = new.deck;
        if !self.is_in(new.requester.user_id, deck.channel) {
            return Err(AddRefusal::NotInChannel);
        }
        let id = self.next_id()?;
        let entry = Entry {
            launch: playlist.unwrap_or(id),
            trace: match playlist {
                Some(_) => Trace::Settled,
                None => Trace::Due(origin(&new)),
            },
            note: None,
            shown: new.shown(id),
        };
        let place = match self.queues.get_mut(&deck) {
            Some(queue) => {
                let place = queue.add(entry)?;
                self.untold.queue(deck, queue.take_changes());
                place
            }
            None => {
                let first = QueuePlace::new(0).map_err(|_| QueueFull)?;
                let queue = Queue::starting(deck.media, entry, now);
                self.queues.insert(deck, queue);
                self.untold.emptied(deck);
                self.change(deck, |_| Outcome::Next);
                first
            }
        };
        self.launched += 1;
        Ok(place)
    }

    /// Identifier of the next entry to be added.
    fn next_id(&self) -> Result<PlaybackEntryId, QueueFull> {
        PlaybackEntryId::new(self.launched + 1).map_err(|_| QueueFull)
    }
}

/// Where the note of this entry, or of its playlist, goes.
fn origin(new: &NewEntry) -> NoteOrigin {
    NoteOrigin::new(new.requester.user_id, new.text_channel)
}
