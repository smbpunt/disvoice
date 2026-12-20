//! Home, pure logic (F151, F153, F167 to F171): home
//! figures, sorting of cards and channel opened by a click on a card,
//! calm home or not; live rooms, "Talking about you" and
//! last visit in the neighboring modules. Nothing here reads the network:
//! the figures come from the unreads that the server already counts (F35,
//! F152).

pub(crate) mod live;
pub(crate) mod mentions;
pub(crate) mod visit;

use disvoice_protocol::ChannelId;

use crate::notify::{self, Levels, PlaceKind, ReplyNotice};
use crate::state::ServerState;

/// Maximum number of "Most active servers" cards (F153).
pub(crate) const MAX_CARDS: usize = 5;

/// Unreads of a channel or a server.
///
/// The order of the fields makes the activity order (F153): personal
/// mentions, then `@all` mentions, then unreads. The derived comparison
/// compares them in that order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Activity {
    /// Unreads that cite me by `@nickname`, and those that reply to one of
    /// my messages if the F216 box is checked (F153, F168 to F171,
    /// F174, F177, F180 extended).
    pub(crate) personal: u64,
    /// Unreads that carry `@all`.
    pub(crate) everyone: u64,
    /// All the unreads.
    pub(crate) unread: u64,
    /// Among them, those of my direct messages, each also a personal
    /// mention (F324).
    pub(crate) direct: u64,
    /// Among those, the ones that really cite me by `@nickname`: only they
    /// count in the "mentions of your name" figure.
    pub(crate) direct_mentions: u64,
}

impl Activity {
    /// Sum of two activities.
    fn plus(self, other: Self) -> Self {
        Self {
            personal: self.personal + other.personal,
            everyone: self.everyone + other.everyone,
            unread: self.unread + other.unread,
            direct: self.direct + other.direct,
            direct_mentions: self.direct_mentions + other.direct_mentions,
        }
    }

    /// Au moins un message non lu.
    pub(crate) fn has_unread(self) -> bool {
        self.unread > 0
    }

    /// Unread mentions, personal and `@all` together (F169).
    pub(crate) fn mentions(self) -> u64 {
        self.personal + self.everyone
    }
}

/// What the home knows about an added server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Connected and synchronized: its unreads count.
    Online(Activity),
    /// Offline or connecting: "unreachable", outside the figures.
    Unreachable,
}

/// Figures of the "To read" recap (F151).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    /// Connected servers with at least one unread.
    pub(crate) active_servers: u64,
    /// Unreads and mentions, all connected servers together.
    pub(crate) total: Activity,
    /// Servers offline or connecting.
    pub(crate) unreachable: u64,
}

/// "To read" recap: only connected servers count, the others
/// are counted apart as unreachable (F151).
pub(crate) fn summary(servers: &[Reach]) -> Summary {
    servers
        .iter()
        .fold(Summary::default(), |summary, reach| match reach {
            Reach::Online(activity) => Summary {
                active_servers: summary.active_servers + u64::from(activity.has_unread()),
                total: summary.total.plus(*activity),
                ..summary
            },
            Reach::Unreachable => Summary {
                unreachable: summary.unreachable + 1,
                ..summary
            },
        })
}

/// Sorts by decreasing activity; on a tie, the received order (order of the
/// bar, or of the channel list) is kept: the sort is stable.
fn ranked<T>(mut items: Vec<(T, Activity)>) -> Vec<(T, Activity)> {
    items.sort_by(|(_, left), (_, right)| right.cmp(left));
    items
}

/// "Most active servers" (F153): servers with at least one unread,
/// given in list order, sorted, 5 at most.
pub(crate) fn most_active<T>(servers: Vec<(T, Activity)>) -> Vec<(T, Activity)> {
    let mut active = ranked(
        servers
            .into_iter()
            .filter(|(_, activity)| activity.has_unread())
            .collect(),
    );
    active.truncate(MAX_CARDS);
    active
}

/// Channel opened by a click on a card (F153), among the given channels
/// in list order: the most active, the first on a tie. None,
/// if nothing is left to read (everything has been read since the card was
/// displayed): the server then opens as from "Your servers".
pub(crate) fn best_channel<T>(channels: Vec<(T, Activity)>) -> Option<T> {
    ranked(channels)
        .into_iter()
        .find(|(_, activity)| activity.has_unread())
        .map(|(channel, _)| channel)
}

/// How the unreads of one server count: the replies to my messages
/// (F216), and the level of each place (F343).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Counting<'a> {
    /// "Notify me when someone replies to my messages".
    pub(crate) replies: ReplyNotice,
    /// The levels of the server's places.
    pub(crate) levels: Levels<'a>,
}

impl Counting<'_> {
    /// Does a place of this kind count (F343)?
    pub(crate) fn counts(self, place: ChannelId, kind: PlaceKind) -> bool {
        notify::counts(self.levels.place(place, kind))
    }
}

/// Unreads of a channel; replies to my messages count with the
/// personal mentions if they notify me (F215, F216). Like the
/// server, the client never counts a message in both. A channel set to
/// "Nothing" counts nothing (F343).
pub(crate) fn channel_activity(
    state: &ServerState,
    channel: ChannelId,
    counting: Counting<'_>,
) -> Activity {
    if !counting.counts(channel, PlaceKind::Channel) {
        return Activity::default();
    }
    Activity {
        personal: state.unread_personal_mentions(channel)
            + counting.replies.counted(state.unread_replies(channel)),
        everyone: state.unread_everyone_mentions(channel),
        unread: state.unread(channel),
        direct: 0,
        direct_mentions: 0,
    }
}

/// Unreads of a direct message: each one is personal (F324); nothing for
/// one set to "Nothing" (F343).
pub(crate) fn conversation_activity(
    state: &ServerState,
    conversation: ChannelId,
    counting: Counting<'_>,
) -> Activity {
    if !counting.counts(conversation, PlaceKind::Conversation) {
        return Activity::default();
    }
    let unread = state.unread(conversation);
    Activity {
        personal: unread,
        everyone: 0,
        unread,
        direct: unread,
        direct_mentions: state.unread_personal_mentions(conversation),
    }
}

/// Channels of a server in displayed list order, with their
/// unreads. The server already sends them in that order: uncategorized
/// first, then by category position, then by position
/// (`ServerSnapshot` and `layout_changed`, docs/PROTOCOL.md).
pub(crate) fn channels_in_list_order(
    state: &ServerState,
    counting: Counting<'_>,
) -> Vec<(ChannelId, Activity)> {
    state
        .channels()
        .iter()
        .map(|channel| (channel.id, channel_activity(state, channel.id, counting)))
        .collect()
}

/// Places of chat of a server in the order of its column: its channels,
/// then its direct messages, newest first (F180, F323), with their
/// unreads.
pub(crate) fn places_in_list_order(
    state: &ServerState,
    counting: Counting<'_>,
) -> Vec<(ChannelId, Activity)> {
    let mut places = channels_in_list_order(state, counting);
    places.extend(state.conversations().list().iter().map(|conversation| {
        let id = conversation.id();
        (id, conversation_activity(state, id, counting))
    }));
    places
}

/// Unreads of a server: the sum of those of its channels and of its
/// direct messages (F324).
pub(crate) fn server_activity(state: &ServerState, counting: Counting<'_>) -> Activity {
    places_in_list_order(state, counting)
        .into_iter()
        .fold(Activity::default(), |total, (_, activity)| {
            total.plus(activity)
        })
}

/// Number of people in voice on a server, oneself included.
pub(crate) fn in_voice(state: &ServerState) -> usize {
    state
        .channels()
        .iter()
        .map(|channel| state.voice_participants(channel.id).len())
        .sum()
}

/// Unreads at most, all connected servers together, for the calm
/// home (F171).
pub(crate) const CALM_UNREAD_MAX: u64 = 10;

/// Calm home (F171): no unread mention and 10 unreads at most
/// across all connected servers.
pub(crate) fn is_calm(total: Activity) -> bool {
    total.mentions() == 0 && total.unread <= CALM_UNREAD_MAX
}

#[cfg(test)]
mod tests;
