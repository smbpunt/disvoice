//! What a requester can search (F223): the same messages as those
//! they can read (`can_read_message`), described to be applied in
//! the search query, before the limit of a page.

use disvoice_protocol::{ChannelId, HistoryMode, MessageId};

use super::{
    ChannelPolicy, Channels, Denied, HistoryFloor, Viewer, authorize_chat, can_read_chat,
    readable_floor,
};

/// Messages a search can return: all those of `full` channels, and
/// those of `since_join` channels after the `floor` (F54).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Searchable {
    /// Channels read in full.
    pub(crate) full: Vec<ChannelId>,
    /// Channels in "since arrival".
    pub(crate) since_join: Vec<ChannelId>,
    /// Floor of the requester, for `since_join` channels.
    pub(crate) floor: HistoryFloor,
}

impl Searchable {
    /// Readable channels, sorted according to their history; `floor`
    /// applies to those in "since arrival".
    fn of(
        floor: HistoryFloor,
        channels: impl IntoIterator<Item = (ChannelId, ChannelPolicy)>,
    ) -> Self {
        let mut searchable = Self {
            full: Vec::new(),
            since_join: Vec::new(),
            floor,
        };
        for (channel, policy) in channels {
            match policy.history {
                HistoryMode::Full => searchable.full.push(channel),
                HistoryMode::SinceJoin => searchable.since_join.push(channel),
            }
        }
        searchable
    }

    /// No channel to scan.
    pub(crate) fn is_empty(&self) -> bool {
        self.full.is_empty() && self.since_join.is_empty()
    }

    /// Can message `id` of channel `channel` be returned? Same answer
    /// as `can_read_message` for a readable channel.
    pub(crate) fn admits(&self, channel: ChannelId, id: MessageId) -> bool {
        self.full.contains(&channel)
            || (self.since_join.contains(&channel) && self.floor.admits(id))
    }

    /// Floor common to all scanned channels: when there are only
    /// "since arrival" channels, no message at or under `floor` is
    /// readable; `None` otherwise.
    pub(crate) fn common_floor(&self) -> Option<HistoryFloor> {
        self.full.is_empty().then_some(self.floor)
    }
}

/// Search in a channel ("This channel"): same rights as the history
/// (`fetch_history`). A reserved channel is refused to a member as
/// nonexistent (`not_found`), to the guest of its voice with `forbidden` (F110).
/// In a conversation, the floor is that of the participant (F220, F320).
pub(crate) fn search_in_channel(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
) -> Result<Searchable, Denied> {
    authorize_chat(viewer, channel, policy)?;
    let floor = readable_floor(viewer, policy).unwrap_or(viewer.history_floor);
    Ok(Searchable::of(floor, [(channel, policy)]))
}

/// Search in the whole server: the channels whose chat `viewer` reads,
/// without the reserved channel where they are only a voice guest (F110, F223).
pub(crate) fn search_on_server(viewer: Viewer, channels: &Channels) -> Searchable {
    let readable = channels
        .iter()
        .map(|(channel, rules)| (channel.id, rules.policy))
        .filter(|(_, policy)| can_read_chat(viewer, *policy));
    Searchable::of(viewer.history_floor, readable)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelType, ErrorCode};

    use super::super::{Powers, can_read_message};
    use super::*;
    use crate::channel_settings::fixtures::{channel, reserved};
    use crate::channel_settings::{Inherited, OwnSettings};
    use crate::rights::channel_fixtures::open_channels;

    fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
        disvoice_protocol::Id::new(value).unwrap()
    }

    /// Channel 1 is read in full, 2 since arrival, 3 and 4 are the same,
    /// reserved to the admins; only those of `kept`.
    fn channels_among(kept: &[u64]) -> Channels {
        let channels = [
            (1, HistoryMode::Full, OwnSettings::default()),
            (2, HistoryMode::SinceJoin, OwnSettings::default()),
            (3, HistoryMode::Full, reserved()),
            (4, HistoryMode::SinceJoin, reserved()),
        ];
        let kept = channels.into_iter().filter(|(id, ..)| kept.contains(id));
        let channels = kept.map(|(id, history, own)| {
            let history = Inherited::Own(history);
            channel(id, ChannelType::Text, OwnSettings { history, ..own })
        });
        open_channels(channels.collect())
    }

    fn channels() -> Channels {
        channels_among(&[1, 2, 3, 4])
    }

    fn viewers() -> Vec<Viewer> {
        let floor = HistoryFloor::new(5);
        let guest = Viewer {
            guest: Some(id(3)),
            ..Viewer::new(Powers::member(), floor)
        };
        vec![
            Viewer::new(Powers::member(), floor),
            Viewer::new(Powers::admin(), floor),
            guest,
        ]
    }

    /// F223: "whole server" admits exactly the messages that the
    /// requester can read, member, admin or guest.
    #[test]
    fn the_server_scope_admits_what_the_viewer_reads() {
        for viewer in viewers() {
            let channels = channels();
            let searchable = search_on_server(viewer, &channels);
            for (channel, rules) in channels.iter() {
                let policy = rules.policy;
                for message in 1..=9 {
                    let readable = can_read_message(viewer, policy, id(message));
                    let admitted = searchable.admits(channel.id, id(message));
                    assert_eq!(admitted, readable, "{viewer:?} {channel:?} {message}");
                }
            }
        }
    }

    /// F223, F110: "this channel" follows the history: reserved channel refused
    /// to the member as nonexistent, to the guest with `forbidden`.
    #[test]
    fn the_channel_scope_follows_history_rights() {
        let [member, admin, guest] = viewers()[..] else {
            unreachable!()
        };
        let reserved = channels().policy(id(3)).unwrap();
        let refused = |viewer| {
            let denied = search_in_channel(viewer, id(3), reserved).unwrap_err();
            ErrorCode::from(denied)
        };
        assert_eq!(refused(member), ErrorCode::NotFound);
        assert_eq!(refused(guest), ErrorCode::Forbidden);
        let searchable = search_in_channel(admin, id(3), reserved).unwrap();
        assert_eq!(searchable.full, [id(3)]);
        assert!(searchable.since_join.is_empty());
        let since = channels().policy(id(2)).unwrap();
        let searchable = search_in_channel(member, id(2), since).unwrap();
        assert_eq!(searchable.since_join, [id(2)]);
        assert_eq!(searchable.common_floor(), Some(HistoryFloor::new(5)));
        assert!(!searchable.admits(id(2), id(5)));
        assert!(searchable.admits(id(2), id(6)));
        assert!(!searchable.admits(id(1), id(6)), "other channel");
    }

    /// The common floor applies only without a full channel; a guest with no
    /// other readable channel has nothing to scan.
    #[test]
    fn common_floor_and_emptiness() {
        let [member, _, guest] = viewers()[..] else {
            unreachable!()
        };
        assert_eq!(search_on_server(member, &channels()).common_floor(), None);
        let reserved_only = channels_among(&[3, 4]);
        assert!(search_on_server(guest, &reserved_only).is_empty());
        assert!(search_on_server(member, &Channels::default()).is_empty());
    }
}
