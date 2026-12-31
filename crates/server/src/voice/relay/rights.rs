//! New rights: whoever may no longer stay in their channel leaves it (F74,
//! F110), and what is no longer allowed there ends, priorities (F429) and
//! videos (F119, F469).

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
            if self.rights.may_speak_with_priority(user).is_err() {
                self.end_priority(user);
            }
            if let Some(reason) = self.rights.lost_seat(user, seat.channel, seat.guest) {
                self.leave(user, reason, now);
            }
        }
        for (video, channel) in self.snapshot().videos() {
            let allowed = self.rights.may_send_video(video.user, channel, video.kind);
            if allowed.is_err() {
                // On, as listed just before.
                let _ = self.stop_video(video, ShareStopReason::NotAllowed);
            }
        }
    }
}
