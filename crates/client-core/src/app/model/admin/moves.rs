//! Order of the categories and of the channels, changed by a drag or by the
//! arrows of the keyboard (F581). Places are named by what they are beside,
//! never by a rank: another admin may change the list during the gesture.

use disvoice_protocol::{CategoryId, ChannelId, ClientMessage, Position};

use super::Request;
use crate::app::intent::{AdminTarget, Arrow, PlaceSpot};
use crate::app::panels::admin::ChannelsPanel;
use crate::i18n::AdminAction;
use crate::state::ServerState;

/// The channels of each category, as the "Channels" tab lists them: first
/// those outside any, even when there are none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelOrder(Vec<(Option<CategoryId>, Vec<ChannelId>)>);

/// Where something goes. The rank does not count what moves, as the server
/// reads a [`Position`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    /// A category, among the others.
    Category(CategoryId, usize),
    /// A channel, in this category.
    Channel(ChannelId, Option<CategoryId>, usize),
}

impl ChannelOrder {
    pub(crate) fn new(
        categories: impl Iterator<Item = CategoryId>,
        channels: impl Iterator<Item = (ChannelId, Option<CategoryId>)> + Clone,
    ) -> Self {
        let inside = |category| {
            let channels = channels.clone().filter(|(_, parent)| *parent == category);
            (category, channels.map(|(channel, _)| channel).collect())
        };
        let categories = categories.map(Some);
        Self(
            std::iter::once(None)
                .chain(categories)
                .map(inside)
                .collect(),
        )
    }

    pub(super) fn of(state: &ServerState) -> Self {
        let channels = state.channels().iter();
        Self::new(
            state.categories().iter().map(|category| category.id),
            channels.map(|channel| (channel.id, channel.category_id)),
        )
    }

    /// Where `moved` goes, let go at `spot`; `None` if it stays where it is,
    /// or if either is gone.
    pub(crate) fn dropped(&self, moved: AdminTarget, spot: PlaceSpot) -> Option<Landing> {
        match moved {
            AdminTarget::Category(id) => {
                let from = self.category(id)?;
                let to = match spot {
                    PlaceSpot::First => 0,
                    PlaceSpot::Last => self.0.len() - 1,
                    // The channels outside any category stay first.
                    PlaceSpot::Before(onto) => self.group_of(onto)?.saturating_sub(1),
                    PlaceSpot::After(onto) => self.group_of(onto)?,
                };
                Some(Landing::Category(id, without_moved(from, to)?))
            }
            AdminTarget::Channel(id) => {
                let (from, index) = self.channel(id)?;
                let (to, place) = self.channel_spot(spot)?;
                let rank = if from == to {
                    without_moved(index, place)?
                } else {
                    place
                };
                Some(Landing::Channel(id, self.0.get(to)?.0, rank))
            }
        }
    }

    /// Where one press of an arrow takes `moved`; `None` at the end of the
    /// list. A channel goes from one category to the next.
    fn pushed(&self, moved: AdminTarget, arrow: Arrow) -> Option<Landing> {
        match moved {
            AdminTarget::Category(id) => {
                let from = self.category(id)?;
                let to = match arrow {
                    Arrow::Up => from.checked_sub(1)?,
                    // One group more than the categories.
                    Arrow::Down => Some(from + 1).filter(|to| to + 1 < self.0.len())?,
                };
                Some(Landing::Category(id, to))
            }
            AdminTarget::Channel(id) => {
                let (group, index) = self.channel(id)?;
                let (to, rank) = match arrow {
                    Arrow::Up if index > 0 => (group, index - 1),
                    Arrow::Up => {
                        let above = group.checked_sub(1)?;
                        (above, self.0.get(above)?.1.len())
                    }
                    Arrow::Down if index + 1 < self.0.get(group)?.1.len() => (group, index + 1),
                    Arrow::Down => (group + 1, 0),
                };
                Some(Landing::Channel(id, self.0.get(to)?.0, rank))
            }
        }
    }

    /// Group and rank of a spot for a channel, the one that moves still
    /// counted.
    fn channel_spot(&self, spot: PlaceSpot) -> Option<(usize, usize)> {
        let end_of = |group: usize| Some((group, self.0.get(group)?.1.len()));
        match spot {
            PlaceSpot::First => Some((0, 0)),
            PlaceSpot::Last => end_of(self.0.len() - 1),
            PlaceSpot::Before(AdminTarget::Channel(onto)) => self.channel(onto),
            PlaceSpot::After(AdminTarget::Channel(onto)) => {
                let (group, index) = self.channel(onto)?;
                Some((group, index + 1))
            }
            // Over a category is the end of the one above.
            PlaceSpot::Before(onto @ AdminTarget::Category(_)) => {
                end_of(self.group_of(onto)?.checked_sub(1)?)
            }
            PlaceSpot::After(onto @ AdminTarget::Category(_)) => Some((self.group_of(onto)?, 0)),
        }
    }

    /// What `rank` in this category, from the order `asked`, has become: still
    /// after the same channel. The same rank if that one left.
    fn place_again(
        &self,
        asked: &Self,
        (moved, category): (ChannelId, Option<CategoryId>),
        rank: Position,
    ) -> Position {
        let before = usize::try_from(rank.0)
            .ok()
            .and_then(|rank| rank.checked_sub(1));
        let after = before.and_then(|before| asked.others(category, moved).nth(before));
        let place = after.and_then(|after| self.others(category, moved).position(|id| id == after));
        let place = place.and_then(|place| u32::try_from(place + 1).ok());
        place.map_or(rank, Position)
    }

    /// The channels of a category, but for the one that moves.
    fn others(
        &self,
        category: Option<CategoryId>,
        moved: ChannelId,
    ) -> impl Iterator<Item = ChannelId> {
        let group = self.0.iter().find(move |(of, _)| *of == category);
        let channels = group.into_iter().flat_map(|(_, channels)| channels);
        channels.copied().filter(move |channel| *channel != moved)
    }

    /// Rank of the group that a row belongs to.
    fn group_of(&self, target: AdminTarget) -> Option<usize> {
        match target {
            AdminTarget::Category(id) => self.0.iter().position(|(of, _)| *of == Some(id)),
            AdminTarget::Channel(id) => self.channel(id).map(|(group, _)| group),
        }
    }

    /// Rank of a category among the others.
    fn category(&self, id: CategoryId) -> Option<usize> {
        self.group_of(AdminTarget::Category(id))?.checked_sub(1)
    }

    /// Group of a channel, and its rank there.
    fn channel(&self, id: ChannelId) -> Option<(usize, usize)> {
        let mut groups = self.0.iter().enumerate();
        groups.find_map(|(group, (_, channels))| {
            let index = channels.iter().position(|channel| *channel == id)?;
            Some((group, index))
        })
    }
}

/// Rank `to` once what is at `from` is taken out; `None`: it comes back to its
/// place.
pub(super) fn without_moved(from: usize, to: usize) -> Option<usize> {
    let rank = if from < to { to - 1 } else { to };
    (rank != from).then_some(rank)
}

/// What a drop sends; nothing if nothing moves.
pub(super) fn drop_at(
    panel: &mut ChannelsPanel,
    state: &ServerState,
    (moved, spot): (AdminTarget, PlaceSpot),
) -> Option<Request> {
    let order = ChannelOrder::of(state);
    let landing = order.dropped(moved, spot)?;
    panel.moving = Some(order);
    request(landing)
}

/// What an arrow on a handle sends; nothing at the end of the list, nor before
/// the answer to the move before: a key held goes at the pace of the server.
pub(super) fn push(
    panel: &mut ChannelsPanel,
    state: &ServerState,
    (moved, arrow): (AdminTarget, Arrow),
) -> Option<Request> {
    let order = ChannelOrder::of(state);
    if panel.moving.as_ref() == Some(&order) {
        return None;
    }
    let landing = order.pushed(moved, arrow)?;
    panel.moving = Some(order);
    request(landing)
}

/// The move of a channel sent again, once agreed to: beside the same channel as
/// when it was `asked` about, wherever that one is by now. The arrows wait for
/// its answer.
pub(super) fn leaves_again(
    panel: &mut ChannelsPanel,
    (asked, state): (&ChannelOrder, &ServerState),
    request: &mut ClientMessage,
) {
    if let ClientMessage::MoveChannel {
        channel_id,
        category_id,
        position,
        ..
    } = request
    {
        let now = ChannelOrder::of(state);
        *position = now.place_again(asked, (*channel_id, *category_id), *position);
        panel.moving = Some(now);
    }
}

fn request(landing: Landing) -> Option<Request> {
    let position = |rank| u32::try_from(rank).ok().map(Position);
    Some(match landing {
        Landing::Category(category_id, rank) => (
            ClientMessage::MoveCategory {
                category_id,
                position: position(rank)?,
            },
            AdminAction::MoveCategory,
        ),
        Landing::Channel(channel_id, category_id, rank) => (
            ClientMessage::MoveChannel {
                channel_id,
                category_id,
                position: position(rank)?,
                confirmed: None,
            },
            AdminAction::MoveChannel,
        ),
    })
}
