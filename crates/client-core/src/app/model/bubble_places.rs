//! Where I moved the bubbles (F482): each place is kept as long as the share
//! lasts, watched or not, and for me alone.

use std::collections::HashMap;

use disvoice_protocol::UserId;

use super::super::states::ServerStates;
use super::AppModel;
use super::bubble::BubblePlace;
use crate::media::VideoId;
use crate::servers::ServerId;

/// Places of the bubbles moved, by the one who shares.
#[derive(Debug, Clone, Default)]
pub(crate) struct BubblePlaces(HashMap<(ServerId, UserId), BubblePlace>);

impl AppModel {
    /// The bubble over the share of `user`, if there is one, is dragged there.
    pub(super) fn move_bubble(&mut self, user: UserId, place: BubblePlace) {
        let shown = self.share.watched.carrier(VideoId::webcam(user)).is_some();
        if let Some((server, _)) = self.share.place.filter(|_| shown) {
            self.share.bubbles.0.insert((server, user), place);
        }
    }

    /// Where the bubble over the share of `user` is.
    pub(crate) fn bubble_place(&self, user: UserId) -> BubblePlace {
        let place = self
            .share
            .place
            .and_then(|(server, _)| self.share.bubbles.0.get(&(server, user)));
        place.copied().unwrap_or_default()
    }

    /// The shares that are over take the places of their bubbles with them.
    pub(super) fn forget_ended_bubbles(&mut self, states: &dyn ServerStates) {
        self.share.bubbles.0.retain(|(server, user), _| {
            let state = states.state(*server);
            state.is_some_and(|state| state.shares().iter().any(|share| share.user_id == *user))
        });
    }
}
