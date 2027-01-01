//! New rights: whoever may no longer stay in their channel leaves it (F74,
//! F110), and what is no longer allowed there ends: their voice (F605),
//! priorities (F429) and videos (F119, F469).

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::ShareStopReason;

use super::Relay;
use crate::rights::RightsTable;

impl Relay {
    /// Applies a table whole: from now on every request is judged by it, and
    /// what it forbids ends at once. An older table is ignored.
    pub(crate) fn follow(&mut self, table: Arc<RightsTable>, now: Instant) {
        if table.revision() <= self.rights.revision() {
            return;
        }
        self.rights = table;
        for (user, seat) in self.presence.seats() {
            if let Some(reason) = self.rights.lost_seat(user, seat.channel, seat.guest) {
                self.leave(user, reason, now);
                continue;
            }
            self.follow_speech(user, seat);
            let occupant = (user, seat.guest);
            let priority = self.rights.may_speak_with_priority(occupant, seat.channel);
            if priority.is_err() {
                self.end_priority(user);
            }
        }
        for (video, channel) in self.snapshot().videos() {
            if self.may_send_video(video, channel).is_err() {
                // On, as listed just before.
                let _ = self.stop_video(video, ShareStopReason::NotAllowed);
            }
        }
    }
}
