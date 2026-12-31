//! Buttons of a whole queue, and its order (F562): they act on this queue
//! alone. The server checks the rights and remains the judge; nothing changes
//! here before it says so.

use disvoice_protocol::{PlaybackMedia, PlaybackRequest};

use super::super::super::command::Command;
use super::super::super::intent::QueueOrder;
use super::super::super::playback::{ChannelFacts, moved};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::QueueOf;
use super::commands::order;
use super::orders::Pressed;

impl AppModel {
    pub(super) fn queue_order(
        &mut self,
        of: QueueOf,
        asked: QueueOrder,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let ((server, channel_id), media) = of;
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let facts = ChannelFacts::of(state, channel_id);
        let clear = PlaybackRequest::ClearPlaybackQueue { channel_id, media };
        let request = match asked {
            QueueOrder::Clear => {
                let clears = takes_away(&facts, (media, asked));
                (clears && self.first_press(Pressed::Whole(of))).then_some(clear)
            }
            // Given the right to moderate meanwhile, it would empty the queue of all.
            QueueOrder::ClearMine => {
                let mine = facts.moderates().is_err() && facts.may_clear(media).is_ok();
                (mine && self.first_press(Pressed::Whole(of))).then_some(clear)
            }
            QueueOrder::Stop => {
                let stops =
                    takes_away(&facts, (media, asked)) && self.first_press(Pressed::Whole(of));
                stops.then_some(PlaybackRequest::StopPlayback { channel_id, media })
            }
            QueueOrder::Move { entry, onto } => facts
                .orders()
                .then(|| moved(facts.queue(media), entry, onto))
                .flatten(),
        };
        let request = request.map(|request| order(server, request, None));
        request.into_iter().collect()
    }

    /// Is this queue on screen, and would `order` take something away there
    /// that I may take?
    pub(in super::super) fn queue_waits(
        &self,
        of: QueueOf,
        order: QueueOrder,
        states: &dyn ServerStates,
    ) -> bool {
        let ((server, channel), media) = of;
        // Another page has no column.
        let shown = self.side.shown.queue() == Some(of) && self.selected() == Some(server);
        shown
            && states
                .state(server)
                .is_some_and(|state| takes_away(&ChannelFacts::of(state, channel), (media, order)))
    }
}

/// Would this order on the queue of all take something away, and may I?
fn takes_away(facts: &ChannelFacts<'_>, (media, order): (PlaybackMedia, QueueOrder)) -> bool {
    match order {
        QueueOrder::Clear => facts.moderates().is_ok() && facts.may_clear(media).is_ok(),
        QueueOrder::Stop => facts.may_stop(media).is_ok(),
        QueueOrder::ClearMine | QueueOrder::Move { .. } => false,
    }
}
