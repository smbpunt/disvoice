//! Buttons of a whole queue, and its order (F562): they act on this queue
//! alone. The server checks the rights and remains the judge; nothing changes
//! here before it says so.

use disvoice_protocol::{PlaybackRequest, Role};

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
            QueueOrder::AskClear => {
                if self.asks_before_clearing(of, states) && self.first_press(Pressed::Whole(of)) {
                    self.playback.clearing = Some(of);
                }
                None
            }
            QueueOrder::Keep => {
                if self.first_press(Pressed::Whole(of)) {
                    self.playback.clearing = None;
                }
                None
            }
            QueueOrder::Clear => {
                let agreed = self.playback.clearing == Some(of);
                (agreed && self.first_press(Pressed::Whole(of))).then(|| {
                    self.playback.clearing = None;
                    clear
                })
            }
            // Made an admin meanwhile, it would empty the queue of all.
            QueueOrder::ClearMine => {
                let mine = state.role() == Role::Member && facts.may_clear(media).is_ok();
                (mine && self.first_press(Pressed::Whole(of))).then_some(clear)
            }
            QueueOrder::Stop => {
                let stops = facts.may_stop(media).is_ok() && self.first_press(Pressed::Whole(of));
                stops.then_some(PlaybackRequest::StopPlayback { channel_id, media })
            }
            QueueOrder::Move { entry, onto } => facts
                .admin()
                .ok()
                .and_then(|()| moved(facts.queue(media), entry, onto)),
        };
        let request = request.map(|request| order(server, request, None));
        request.into_iter().collect()
    }

    /// Would "Empty the queue" remove something there, and may I?
    fn asks_before_clearing(
        &self,
        ((server, channel), media): QueueOf,
        states: &dyn ServerStates,
    ) -> bool {
        states.state(server).is_some_and(|state| {
            let facts = ChannelFacts::of(state, channel);
            facts.admin().is_ok() && facts.may_clear(media).is_ok()
        })
    }

    /// After each action or event: the question goes with its queue, with what
    /// it would remove and with the right to.
    pub(super) fn settle_clearing(&mut self, states: &dyn ServerStates) {
        let shown = self.side.shown.queue();
        // Another page has no column.
        let shown = shown.filter(|((server, _), _)| self.selected() == Some(*server));
        let asked = self.playback.clearing.filter(|of| shown == Some(*of));
        self.playback.clearing = asked.filter(|of| self.asks_before_clearing(*of, states));
    }
}
