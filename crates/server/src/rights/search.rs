//! What a requester can search (F223): the same messages as those
//! they can read (`can_read_message`), described to be applied in
//! the search query, before the limit of a page.

use disvoice_protocol::{ChannelId, ChannelInfo, HistoryMode, MessageId};

use super::{
    ChannelPolicy, Denied, HistoryFloor, Viewer, authorize, can_read_chat, chat_action,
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
    authorize(viewer.powers, chat_action(viewer, channel, policy))?;
    let floor = readable_floor(viewer, policy).unwrap_or(viewer.history_floor);
    Ok(Searchable::of(floor, [(channel, policy)]))
}

/// Search in the whole server: the channels whose chat `viewer` reads,
/// without the reserved channel where they are only a voice guest (F110, F223).
pub(crate) fn search_on_server(viewer: Viewer, channels: &[ChannelInfo]) -> Searchable {
    let readable = channels
        .iter()
        .map(|channel| (channel.id, ChannelPolicy::of(channel)))
        .filter(|(_, policy)| can_read_chat(viewer, *policy));
    Searchable::of(viewer.history_floor, readable)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, ErrorCode, Position,
    };

    use super::super::{Powers, can_read_message};
    use super::*;

    fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
        disvoice_protocol::Id::new(value).unwrap()
    }

    fn channel(n: u64, history: HistoryMode, audience: ChannelAudience) -> ChannelInfo {
        ChannelInfo {
            id: id(n),
            category_id: None,
            name: ChannelName::new(format!("c{n}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history,
            audience,
            formatting: ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        }
    }

    /// One channel of each kind: full, "since arrival", reserved
    /// full, reserved "since arrival".
    fn channels() -> Vec<ChannelInfo> {
        let (full, since) = (HistoryMode::Full, HistoryMode::SinceJoin);
        let (all, admins) = (ChannelAudience::Everyone, ChannelAudience::Admins);
        vec![
            channel(1, full, all),
            channel(2, since, all),
            channel(3, full, admins),
            channel(4, since, admins),
        ]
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
            let searchable = search_on_server(viewer, &channels());
            for channel in channels() {
                let policy = ChannelPolicy::of(&channel);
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
        let reserved = ChannelPolicy::of(&channels()[2]);
        let refused = |viewer| {
            let denied = search_in_channel(viewer, id(3), reserved).unwrap_err();
            ErrorCode::from(denied)
        };
        assert_eq!(refused(member), ErrorCode::NotFound);
        assert_eq!(refused(guest), ErrorCode::Forbidden);
        let searchable = search_in_channel(admin, id(3), reserved).unwrap();
        assert_eq!(searchable.full, [id(3)]);
        assert!(searchable.since_join.is_empty());
        let since = ChannelPolicy::of(&channels()[1]);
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
        let reserved_only = &channels()[2..];
        assert!(search_on_server(guest, reserved_only).is_empty());
        assert!(search_on_server(member, &[]).is_empty());
    }
}
