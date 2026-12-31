//! The rights of the playbacks (F541, F542): the table of everyone, by which
//! each request and each launch is judged, and what a newer one removes.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ErrorCode, PlaybackEntryId};

use super::Playbacks;
use crate::playback::handle::{Asker, Order};
use crate::rights::playback::learns_channels;
use crate::rights::{RightsTable, voice_channel};
use crate::voice::Participant;

impl Playbacks {
    /// Applies a table whole, and removes the entries that their requester,
    /// connected or not, could no longer launch, those that play included; an
    /// older table is ignored. Only these are removed: someone who left, was
    /// banned or no longer sees the channel is absent, and those who are left
    /// control their entries (F522).
    pub(in crate::playback) fn follow(&mut self, table: Arc<RightsTable>, now: Duration) {
        if table.revision() <= self.rights.revision() {
            return;
        }
        self.rights = table;
        let rights = &self.rights;
        let unallowed: HashSet<PlaybackEntryId> = self
            .launched()
            .filter(|entry| {
                let place = entry.deck.channel;
                rights.may_launch(entry.requester, place).is_err()
            })
            .map(|entry| entry.entry_id)
            .collect();
        if !unallowed.is_empty() {
            self.remove(&unallowed, now);
        }
    }

    /// The session `who` and its role now, to run this request; `forbidden`
    /// for an unknown identity. An admin, who reaches the channels where they
    /// are not, learns whether the one they name exists; a member is only told
    /// whether they are in it.
    pub(in crate::playback) fn asker(
        &self,
        who: Participant,
        order: &Order,
    ) -> Result<Asker, ErrorCode> {
        let role = self.rights.role_of(who.user).ok_or(ErrorCode::Forbidden)?;
        if let Some(channel) = named_channel(order).filter(|_| learns_channels(role)) {
            voice_channel(self.rights.layout(), channel)?;
        }
        Ok(Asker { who, role })
    }
}

/// Channel that this request names, instead of an entry.
fn named_channel(order: &Order) -> Option<ChannelId> {
    match order {
        Order::Clear(deck) | Order::Stop(deck) => Some(deck.channel),
        Order::Fetch { channel } => Some(*channel),
        Order::Control { .. }
        | Order::Move { .. }
        | Order::Watch { .. }
        | Order::Unwatch { .. }
        | Order::Plays { .. }
        | Order::Refuses { .. } => None,
    }
}
