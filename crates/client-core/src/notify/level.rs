//! Notification levels (F342, F343): "All", "Mentions only" or
//! "Nothing", set by server, channel and conversation, and how a place
//! without a setting inherits one. Kept by the client only, never sent to
//! the server.

use std::collections::BTreeMap;

use disvoice_protocol::ChannelId;
use serde::{Deserialize, Serialize};

/// Notification level of a server or a place (F342).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Every message warns me.
    All,
    /// Only `@nickname`, `@all` and the replies warn me (F343).
    Mentions,
    /// Nothing warns me, and the place no longer counts (F343).
    Nothing,
}

impl Level {
    /// The three levels, in the order of the menu.
    pub const ALL: [Level; 3] = [Level::All, Level::Mentions, Level::Nothing];

    /// The client's "Default level" at first: "Mentions only" (F342).
    pub(crate) const DEFAULT: Level = Level::Mentions;
}

impl Default for Level {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Does a place of this level count in the badges, on the server's card,
/// in the application badge and on the home (F343, F354)? Not one set to
/// "Nothing"; the server still counts its unreads.
pub(crate) fn counts(level: Level) -> bool {
    match level {
        Level::All | Level::Mentions => true,
        Level::Nothing => false,
    }
}

/// The levels set on one server: its own, and those of its places. The
/// channels and the conversations apart: the server gives the
/// identifier of a deleted place to the next one, of either kind, and a
/// level never passes from one kind to the other. Read leniently: an
/// unknown value loses its entry only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ServerLevels {
    /// The server's level; `None`: the client's default.
    #[serde(
        deserialize_with = "crate::app::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) server: Option<Level>,
    /// Levels set on a channel, by identifier.
    #[serde(
        deserialize_with = "lenient_entries",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(crate) channels: BTreeMap<ChannelId, Level>,
    /// Levels set on a conversation, by identifier.
    #[serde(
        deserialize_with = "lenient_entries",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(crate) conversations: BTreeMap<ChannelId, Level>,
}

impl ServerLevels {
    /// The levels set on places of this kind.
    pub(crate) fn of_kind(&self, kind: PlaceKind) -> &BTreeMap<ChannelId, Level> {
        match kind {
            PlaceKind::Channel => &self.channels,
            PlaceKind::Conversation => &self.conversations,
        }
    }

    /// The levels set on places of this kind, to change them.
    pub(crate) fn of_kind_mut(&mut self, kind: PlaceKind) -> &mut BTreeMap<ChannelId, Level> {
        match kind {
            PlaceKind::Channel => &mut self.channels,
            PlaceKind::Conversation => &mut self.conversations,
        }
    }
}

/// A map read back entry by entry: one whose key or value is unknown is
/// left out, the others kept; anything but an object, nothing.
pub(crate) fn lenient_entries<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: Ord + serde::de::DeserializeOwned,
    V: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let serde_json::Value::Object(entries) = value else {
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| {
            // A number (an identifier) or a text (an address).
            let key = serde_json::from_str(&key)
                .or_else(|_| serde_json::from_value(serde_json::Value::String(key)))
                .ok()?;
            let value = serde_json::from_value(value).ok()?;
            Some((key, value))
        })
        .collect())
}

/// Kind of place, for its inheritance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    /// A channel of the server: it follows its server.
    Channel,
    /// A direct message or a group: "All", unless its server is set to
    /// "Nothing".
    Conversation,
}

/// The levels of one server as they apply, with the client's default.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Levels<'a> {
    set: Option<&'a ServerLevels>,
    default: Level,
}

impl<'a> Levels<'a> {
    /// The levels `set` on a server (none: nothing set), under the
    /// client's `default`.
    pub(crate) fn new(set: Option<&'a ServerLevels>, default: Level) -> Self {
        Self { set, default }
    }

    /// Level of the server: its own, otherwise the client's default (F342).
    pub(crate) fn server(self) -> Level {
        self.set.and_then(|set| set.server).unwrap_or(self.default)
    }

    /// Level set on the place itself, if any.
    pub(crate) fn own(self, place: ChannelId, kind: PlaceKind) -> Option<Level> {
        self.set
            .and_then(|set| set.of_kind(kind).get(&place).copied())
    }

    /// Level of a place (F342): its own; otherwise a channel follows its
    /// server, and a conversation is "All" unless its server is "Nothing".
    pub(crate) fn place(self, place: ChannelId, kind: PlaceKind) -> Level {
        if let Some(own) = self.own(place, kind) {
            return own;
        }
        match (kind, self.server()) {
            (PlaceKind::Channel, server) => server,
            (PlaceKind::Conversation, Level::Nothing) => Level::Nothing,
            (PlaceKind::Conversation, Level::All | Level::Mentions) => Level::All,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> ChannelId {
        ChannelId::new(value).unwrap_or_else(|error| panic!("{error}"))
    }

    /// F342: a channel follows its server, which follows the client's
    /// default; its own setting wins.
    #[test]
    fn a_channel_inherits_from_its_server_then_the_default() {
        let channel = id(3);
        let nothing_set = Levels::new(None, Level::Mentions);
        assert_eq!(
            nothing_set.place(channel, PlaceKind::Channel),
            Level::Mentions
        );
        assert_eq!(
            Levels::new(None, Level::All).place(channel, PlaceKind::Channel),
            Level::All
        );
        let server = ServerLevels {
            server: Some(Level::Nothing),
            ..ServerLevels::default()
        };
        let levels = Levels::new(Some(&server), Level::All);
        assert_eq!(levels.server(), Level::Nothing);
        assert_eq!(levels.place(channel, PlaceKind::Channel), Level::Nothing);
        let own = ServerLevels {
            server: Some(Level::Nothing),
            channels: BTreeMap::from([(channel, Level::All)]),
            ..ServerLevels::default()
        };
        let levels = Levels::new(Some(&own), Level::Mentions);
        assert_eq!(levels.place(channel, PlaceKind::Channel), Level::All);
        assert_eq!(levels.place(id(4), PlaceKind::Channel), Level::Nothing);
    }

    /// F342: a conversation without a setting is "All", whatever the
    /// server says, unless the server is "Nothing" (set, or by the
    /// default); its own setting wins.
    #[test]
    fn a_conversation_is_all_unless_its_server_is_nothing() {
        let conversation = id(9);
        for default in [Level::All, Level::Mentions] {
            let levels = Levels::new(None, default);
            assert_eq!(
                levels.place(conversation, PlaceKind::Conversation),
                Level::All
            );
        }
        assert_eq!(
            Levels::new(None, Level::Nothing).place(conversation, PlaceKind::Conversation),
            Level::Nothing
        );
        let mentions = ServerLevels {
            server: Some(Level::Mentions),
            ..ServerLevels::default()
        };
        assert_eq!(
            Levels::new(Some(&mentions), Level::Nothing)
                .place(conversation, PlaceKind::Conversation),
            Level::All
        );
        let nothing = ServerLevels {
            server: Some(Level::Nothing),
            conversations: BTreeMap::from([(conversation, Level::Mentions)]),
            ..ServerLevels::default()
        };
        let levels = Levels::new(Some(&nothing), Level::All);
        assert_eq!(
            levels.place(conversation, PlaceKind::Conversation),
            Level::Mentions
        );
        assert_eq!(
            levels.place(id(10), PlaceKind::Conversation),
            Level::Nothing
        );
    }

    /// I1: a level set on a channel never passes to a conversation that
    /// takes its identifier, nor the reverse.
    #[test]
    fn a_level_stays_with_its_kind_of_place() {
        let place = id(5);
        let set = ServerLevels {
            channels: BTreeMap::from([(place, Level::Nothing)]),
            ..ServerLevels::default()
        };
        let levels = Levels::new(Some(&set), Level::Mentions);
        assert_eq!(levels.place(place, PlaceKind::Channel), Level::Nothing);
        assert_eq!(levels.place(place, PlaceKind::Conversation), Level::All);
    }

    /// F343: only "Nothing" takes a place out of the counts.
    #[test]
    fn only_nothing_takes_a_place_out_of_the_counts() {
        assert!(counts(Level::All));
        assert!(counts(Level::Mentions));
        assert!(!counts(Level::Nothing));
    }
}
