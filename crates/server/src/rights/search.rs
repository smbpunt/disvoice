//! What a requester can search (F223): the same messages as those
//! they can read (`can_read_message`), described to be applied in
//! the search query, before the limit of a page.

use disvoice_protocol::{ChannelId, MessageId};

use super::{
    ChannelPolicy, Denied, HistoryFloor, Viewer, authorize_chat, can_read_chat, readable_floor,
};

/// Messages a search can return: those of each of these channels that its
/// floor admits (F54, F608).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Searchable(Vec<(ChannelId, HistoryFloor)>);

impl Searchable {
    /// What is readable of these places, whose chat the requester reads.
    fn of(places: impl IntoIterator<Item = (ChannelId, ChannelPolicy)>) -> Self {
        let places = places.into_iter();
        let readable = places.filter_map(|(id, policy)| Some((id, readable_floor(policy)?)));
        Self(readable.collect())
    }

    /// These channels, each read in full.
    #[cfg(test)]
    pub(crate) fn whole(channels: &[ChannelId]) -> Self {
        let channels = channels.iter();
        Self(channels.map(|id| (*id, HistoryFloor::BEGINNING)).collect())
    }

    /// Each channel to scan, with its floor.
    pub(crate) fn channels(&self) -> &[(ChannelId, HistoryFloor)] {
        &self.0
    }

    /// No channel to scan.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Can message `id` of channel `channel` be returned? Same answer
    /// as `can_read_message` for a readable channel.
    pub(crate) fn admits(&self, channel: ChannelId, id: MessageId) -> bool {
        let mut channels = self.0.iter();
        channels.any(|(known, floor)| *known == channel && floor.admits(id))
    }

    /// No message at or under it is readable in any of the channels.
    pub(crate) fn common_floor(&self) -> HistoryFloor {
        let floors = self.0.iter().map(|(_, floor)| *floor);
        floors.min().unwrap_or_default()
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
    Ok(Searchable::of([(channel, policy)]))
}

/// Search in the whole server: among its `channels`, as `viewer` reaches them,
/// those whose chat they read, without the reserved channel where they are only
/// a voice guest (F110, F223).
pub(crate) fn search_on_server(
    viewer: Viewer,
    channels: impl IntoIterator<Item = (ChannelId, ChannelPolicy)>,
) -> Searchable {
    let channels = channels.into_iter();
    Searchable::of(channels.filter(|(_, policy)| can_read_chat(viewer, *policy)))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelType, ErrorCode, HistoryMode};

    use super::super::{Channels, Powers, can_read_message};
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

    /// These channels as someone reaches them, whose floor in channel `n` is
    /// `n + 3`; the admins' too, not to count on the absence of a floor there.
    fn reached(channels: &Channels) -> Vec<(ChannelId, ChannelPolicy)> {
        let channels = channels.iter();
        let reached = channels.map(|(channel, rules)| {
            let floor = HistoryFloor::new(channel.id.get() + 3);
            (channel.id, rules.policy.reached(Some(floor)))
        });
        reached.collect()
    }

    /// One of the four channels, as above.
    fn place(channel: u64) -> ChannelPolicy {
        let mut all = reached(&channels()).into_iter();
        all.find(|(known, _)| *known == id(channel)).unwrap().1
    }

    fn viewers() -> Vec<Viewer> {
        let guest = Viewer {
            guest: Some(id(3)),
            ..Viewer::new(Powers::member())
        };
        vec![
            Viewer::new(Powers::member()),
            Viewer::new(Powers::admin()),
            guest,
        ]
    }

    /// F223: "whole server" admits exactly the messages that the
    /// requester can read, member, admin or guest.
    #[test]
    fn the_server_scope_admits_what_the_viewer_reads() {
        for viewer in viewers() {
            let channels = reached(&channels());
            let searchable = search_on_server(viewer, channels.clone());
            for (channel, policy) in channels {
                for message in 1..=9 {
                    let readable = can_read_message(viewer, policy, id(message));
                    let admitted = searchable.admits(channel, id(message));
                    assert_eq!(admitted, readable, "{viewer:?} {channel:?} {message}");
                }
            }
        }
    }

    /// F608: each channel has its own floor, and one without any is not
    /// scanned, even in full and for an admin.
    #[test]
    fn each_channel_has_its_floor_and_none_hides_it() {
        let admin = Viewer::new(Powers::admin());
        let searchable = search_on_server(admin, reached(&channels()));
        let expected = [(1, 0), (2, 5), (3, 0), (4, 7)];
        let expected = expected.map(|(channel, floor)| (id(channel), HistoryFloor::new(floor)));
        assert_eq!(searchable.channels(), expected);
        let channels = channels();
        let nobody = channels
            .iter()
            .map(|(channel, rules)| (channel.id, rules.policy));
        assert!(search_on_server(admin, nobody).is_empty());
    }

    /// F223, F110: "this channel" follows the history: reserved channel refused
    /// to the member as nonexistent, to the guest with `forbidden`.
    #[test]
    fn the_channel_scope_follows_history_rights() {
        let [member, admin, guest] = viewers()[..] else {
            unreachable!()
        };
        let reserved = place(3);
        let refused = |viewer| {
            let denied = search_in_channel(viewer, id(3), reserved).unwrap_err();
            ErrorCode::from(denied)
        };
        assert_eq!(refused(member), ErrorCode::NotFound);
        assert_eq!(refused(guest), ErrorCode::Forbidden);
        let searchable = search_in_channel(admin, id(3), reserved).unwrap();
        assert_eq!(searchable.channels(), [(id(3), HistoryFloor::BEGINNING)]);
        let searchable = search_in_channel(member, id(2), place(2)).unwrap();
        assert_eq!(searchable.channels(), [(id(2), HistoryFloor::new(5))]);
        assert_eq!(searchable.common_floor(), HistoryFloor::new(5));
        assert!(!searchable.admits(id(2), id(5)));
        assert!(searchable.admits(id(2), id(6)));
        assert!(!searchable.admits(id(1), id(6)), "other channel");
    }

    /// The common floor is the lowest, nothing with a full channel; a guest with no
    /// other readable channel has nothing to scan.
    #[test]
    fn common_floor_and_emptiness() {
        let [member, _, guest] = viewers()[..] else {
            unreachable!()
        };
        let floor = |channels: &[u64], viewer| {
            search_on_server(viewer, reached(&channels_among(channels))).common_floor()
        };
        assert_eq!(floor(&[1, 2, 3, 4], member), HistoryFloor::BEGINNING);
        let admin = Viewer::new(Powers::admin());
        assert_eq!(floor(&[2, 4], admin), HistoryFloor::new(5));
        let reserved_only = reached(&channels_among(&[3, 4]));
        assert!(search_on_server(guest, reserved_only).is_empty());
        assert!(search_on_server(member, []).is_empty());
    }
}
