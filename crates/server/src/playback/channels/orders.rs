//! The requests of the sessions on the queues, pure logic: each is checked by
//! `rights::playback`, then acts on the queue of its channel.

use std::time::Duration;

use disvoice_protocol::{ChannelId, ErrorCode, PlaybackAction, PlaybackEntryId, PlaybackMedia};

use super::Playbacks;
use crate::playback::handle::{Asker, Order, Played};
use crate::playback::model::Outcome;
use crate::playback::reports::{Finding, Word};
use crate::rights::playback::{Clearing, may_clear, may_stop, passes_alone, sees_queue};

impl Playbacks {
    /// Runs a request.
    pub(in crate::playback) fn run(
        &mut self,
        asker: Asker,
        order: Order,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        match order {
            Order::Control { entry_id, action } => self.control(asker, entry_id, action, now),
            Order::Clear { channel, media } => self.clear(asker, channel, media),
            Order::Stop { channel, media } => {
                if !may_stop(asker.role) {
                    return Err(ErrorCode::Forbidden);
                }
                self.change(channel, |queue| {
                    queue.remove(|entry| entry.media == media, now)
                });
                Ok(())
            }
            Order::Watch { entry_id } => self.watch(asker, entry_id, now),
            Order::Unwatch { entry_id } => {
                self.unwatch(asker, entry_id, now);
                Ok(())
            }
            Order::Plays { entry_id, played } => self.plays(asker, entry_id, played, now),
            Order::Refuses { entry_id, finding } => self.refuses(asker, entry_id, finding, now),
            Order::Fetch { channel } => {
                if !sees_queue(asker.role, self.sits(asker, channel)) {
                    return Err(ErrorCode::Forbidden);
                }
                self.untold.asked.push((asker.who.user, channel));
                Ok(())
            }
        }
    }

    /// F522, F523.
    fn control(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        action: PlaybackAction,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some((channel, requester)) = self.find(entry_id) else {
            return Ok(());
        };
        self.check_control(asker, channel, requester)?;
        self.try_change(channel, |queue| {
            if queue.is_current(entry_id) {
                return queue.control(action, now);
            }
            Ok(match action {
                PlaybackAction::Remove => {
                    queue.remove_waiting(|entry| entry.shown.entry_id == entry_id)
                }
                PlaybackAction::Pause { .. }
                | PlaybackAction::Resume { .. }
                | PlaybackAction::Seek { .. }
                | PlaybackAction::Skip
                | PlaybackAction::SetSpeed { .. } => Outcome::Unchanged,
            })
        })
    }

    /// F524: the current entry goes on, and what waits of the other kind
    /// stays.
    fn clear(
        &mut self,
        asker: Asker,
        channel: ChannelId,
        media: PlaybackMedia,
    ) -> Result<(), ErrorCode> {
        let clearing = may_clear(asker.role, self.sits(asker, channel));
        let clearing = clearing.ok_or(ErrorCode::Forbidden)?;
        self.change(channel, |queue| {
            queue.remove_waiting(|entry| {
                entry.media == media
                    && match clearing {
                        Clearing::All => true,
                        Clearing::Own => entry.shown.requester.user_id == asker.who.user,
                    }
            })
        });
        Ok(())
    }

    /// F534: from the channel of the entry only.
    fn watch(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.current_channel(asker, entry_id)? else {
            return Ok(());
        };
        self.try_change(channel, |queue| queue.watch(asker.who.user, now))
    }

    /// Nothing to refuse: whoever does not watch changes nothing.
    fn unwatch(&mut self, asker: Asker, entry_id: PlaybackEntryId, now: Duration) {
        if let Ok(Some(channel)) = self.current_channel(asker, entry_id) {
            self.change(channel, |queue| queue.unwatch(asker.who.user, now));
        }
    }

    /// F534: only from someone who watches the entry.
    fn plays(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        played: Played,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.current_channel(asker, entry_id)? else {
            return Ok(());
        };
        let seen = (played.length, played.position);
        self.try_change(channel, |queue| queue.plays(asker.who.user, seen, now))
    }

    /// F536: only from someone who watches the entry; the word of its
    /// requester or of an admin is enough.
    fn refuses(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        finding: Finding,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.current_channel(asker, entry_id)? else {
            return Ok(());
        };
        let user = asker.who.user;
        self.try_change(channel, |queue| {
            let requester = queue.current().shown.requester.user_id;
            let word = match passes_alone(asker.role, user, requester) {
                true => Word::Decides,
                false => Word::Counts,
            };
            queue.refused(user, (finding, word), now)
        })
    }
}
