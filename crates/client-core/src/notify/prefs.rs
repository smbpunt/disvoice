//! The settings of the "Notifications" tab (F349) and the levels of each
//! server and place (F342), kept in `notifications.json` of the client
//! folder, from one launch to the next, by server address; those of a
//! removed server are forgotten. Never sent to a server. Tolerant
//! reading: an unknown value gives the default without losing the rest.

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::ChannelId;
use serde::{Deserialize, Serialize};

use super::level::{Level, Levels, PlaceKind, ServerLevels, lenient_entries};
use crate::app::lenient;
use crate::files::{Visibility, write_atomic};

/// Name of the notifications file in the client folder.
pub(crate) const NOTIFICATIONS_FILE: &str = "notifications.json";

/// A box ticked or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Switch {
    /// Ticked.
    #[default]
    On,
    /// Unticked.
    Off,
}

impl Switch {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

/// "Notify me when someone replies to my messages" (F216), ticked by
/// default. Unticked, a reply to one of my messages is neither
/// highlighted, nor counted, nor announced; a reply that mentions me too
/// remains a mention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyNotice {
    /// Replies warn me like a mention. Default.
    #[default]
    On,
    /// Replies are ordinary messages.
    Off,
}

impl ReplyNotice {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }

    /// What `replies` unread replies count for: themselves if they
    /// warn me, nothing otherwise.
    pub(crate) fn counted(self, replies: u64) -> u64 {
        match self {
            Self::On => replies,
            Self::Off => 0,
        }
    }
}

/// "Hide the preview" (F345), unticked by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preview {
    /// The excerpt of the message. Default.
    #[default]
    Shown,
    /// « Nouveau message » instead.
    Hidden,
}

impl Preview {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

/// Error reading or writing the notifications file.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NotificationPrefsError {
    /// Reading or writing the file.
    #[error("notifications file: {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("invalid notification settings: {0}")]
    Invalid(String),
}

/// The user's notification settings (F342, F349).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct NotificationPrefs {
    /// "System notifications"; ticked by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) system: Switch,
    /// "Default level"; "Mentions only" by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) default_level: Level,
    /// "Notify me for @all"; ticked by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) everyone: Switch,
    /// "Notify me when someone replies to my messages"; ticked by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) replies: ReplyNotice,
    /// "Hide the preview"; unticked by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) preview: Preview,
    /// "Mute message sounds when the system is in "Do not disturb""
    /// (F344); ticked by default.
    #[serde(deserialize_with = "lenient")]
    pub(crate) quiet_sounds: Switch,
    /// Levels set, by server address.
    #[serde(
        deserialize_with = "lenient_entries",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(crate) servers: BTreeMap<String, ServerLevels>,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            system: Switch::On,
            default_level: Level::DEFAULT,
            everyone: Switch::On,
            replies: ReplyNotice::On,
            preview: Preview::Shown,
            quiet_sounds: Switch::On,
            servers: BTreeMap::new(),
        }
    }
}

/// What a level is set on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setting {
    /// The server itself.
    Server,
    /// One of its channels or conversations.
    Place(PlaceKind, ChannelId),
}

impl NotificationPrefs {
    /// The levels of the server at `address`, as they apply.
    pub(crate) fn levels(&self, address: &str) -> Levels<'_> {
        Levels::new(self.servers.get(address), self.default_level)
    }

    /// Sets `level` on the server at `address` or one of its places.
    pub(crate) fn set(&mut self, address: &str, setting: Setting, level: Level) {
        let levels = self.servers.entry(address.to_owned()).or_default();
        match setting {
            Setting::Server => levels.server = Some(level),
            Setting::Place(kind, place) => {
                levels.of_kind_mut(kind).insert(place, level);
            }
        }
    }

    /// Keeps, of the channel levels of the server at `address`, those of
    /// the channels that still exist (I1); `true` if one was dropped.
    pub(crate) fn keep_channels(
        &mut self,
        address: &str,
        exists: impl Fn(ChannelId) -> bool,
    ) -> bool {
        let Some(levels) = self.servers.get_mut(address) else {
            return false;
        };
        let before = levels.channels.len();
        levels.channels.retain(|&channel, _| exists(channel));
        levels.channels.len() != before
    }

    /// Drops the level of a closed conversation (I1); `true` if it had one.
    pub(crate) fn drop_conversation(&mut self, address: &str, conversation: ChannelId) -> bool {
        self.servers
            .get_mut(address)
            .is_some_and(|levels| levels.conversations.remove(&conversation).is_some())
    }

    /// Forgets the levels of a removed server (F342); `true` if there
    /// were any.
    pub(crate) fn forget(&mut self, address: &str) -> bool {
        self.servers.remove(address).is_some()
    }

    /// Reads the settings back from the folder: the defaults if there are
    /// none, an error if the file is not a JSON object.
    pub(crate) fn load(dir: &Path) -> Result<Self, NotificationPrefsError> {
        let path = dir.join(NOTIFICATIONS_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .map_err(|error| NotificationPrefsError::Invalid(error.to_string()))
    }

    /// Reads the settings back; unreadable, the defaults.
    pub(crate) fn load_or_default(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|error| {
            tracing::warn!("{error}: default notification settings");
            Self::default()
        })
    }

    /// Saves the settings in the folder.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), NotificationPrefsError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| NotificationPrefsError::Invalid(error.to_string()))?;
        write_atomic(
            &dir.join(NOTIFICATIONS_FILE),
            text.as_bytes(),
            Visibility::Default,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> ChannelId {
        ChannelId::new(value).unwrap_or_else(|error| panic!("{error}"))
    }

    /// F349: without a file, every box at its default; F342: "Mentions
    /// only" by default.
    #[test]
    fn the_defaults_are_those_of_the_specification() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let read = NotificationPrefs::load(dir.path()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read.system, Switch::On);
        assert_eq!(read.default_level, Level::Mentions);
        assert_eq!(read.everyone, Switch::On);
        assert_eq!(read.replies, ReplyNotice::On);
        assert_eq!(read.preview, Preview::Shown);
        assert_eq!(read.quiet_sounds, Switch::On);
        assert!(read.servers.is_empty());
    }

    /// F342, F349: everything is read back after a relaunch; the levels
    /// of a removed server are forgotten, the others kept.
    #[test]
    fn the_settings_are_read_back_then_forgotten_with_the_server() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let mut prefs = NotificationPrefs {
            system: Switch::Off,
            default_level: Level::All,
            everyone: Switch::Off,
            replies: ReplyNotice::Off,
            preview: Preview::Hidden,
            quiet_sounds: Switch::Off,
            servers: BTreeMap::new(),
        };
        prefs.set("a.example:7000", Setting::Server, Level::Nothing);
        prefs.set(
            "a.example:7000",
            Setting::Place(PlaceKind::Channel, id(5)),
            Level::All,
        );
        prefs.set(
            "b.example:7000",
            Setting::Place(PlaceKind::Channel, id(5)),
            Level::Mentions,
        );
        prefs
            .save(dir.path())
            .unwrap_or_else(|error| panic!("{error}"));
        let read = NotificationPrefs::load(dir.path()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read, prefs);
        let levels = read.levels("a.example:7000");
        assert_eq!(levels.server(), Level::Nothing);
        assert_eq!(levels.place(id(5), PlaceKind::Channel), Level::All);
        let mut read = read;
        assert!(read.forget("a.example:7000"));
        assert!(!read.forget("a.example:7000"));
        assert_eq!(read.levels("a.example:7000").server(), Level::All);
        assert_eq!(
            read.levels("b.example:7000")
                .place(id(5), PlaceKind::Channel),
            Level::Mentions
        );
    }

    /// An unknown value gives its default without losing the rest.
    #[test]
    fn an_unknown_value_gives_its_default() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(
            dir.path().join(NOTIFICATIONS_FILE),
            r#"{"system":"maybe","default_level":"loud","everyone":"off"}"#,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let read = NotificationPrefs::load(dir.path()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read.system, Switch::On);
        assert_eq!(read.default_level, Level::Mentions);
        assert_eq!(read.everyone, Switch::Off);
    }

    /// M7: an unknown level loses its entry only; the other places and
    /// servers are kept.
    #[test]
    fn an_unknown_level_loses_its_entry_only() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(
            dir.path().join(NOTIFICATIONS_FILE),
            r#"{"servers":{
                "a.example:7443":{"server":"loud","channels":{"5":"nothing","6":"loud","x":"all"}},
                "b.example:7443":{"conversations":{"9":"all"}},
                "c.example:7443":"broken"
            }}"#,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let read = NotificationPrefs::load(dir.path()).unwrap_or_else(|error| panic!("{error}"));
        let a = read.levels("a.example:7443");
        assert_eq!(a.server(), Level::Mentions);
        assert_eq!(a.own(id(5), PlaceKind::Channel), Some(Level::Nothing));
        assert_eq!(a.own(id(6), PlaceKind::Channel), None);
        let b = read.levels("b.example:7443");
        assert_eq!(b.own(id(9), PlaceKind::Conversation), Some(Level::All));
        assert_eq!(read.servers.len(), 2);
    }

    /// M7: a file that is not JSON is an error; the defaults are read in
    /// its place.
    #[test]
    fn a_file_that_is_not_json_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(dir.path().join(NOTIFICATIONS_FILE), "not json")
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(
            NotificationPrefs::load(dir.path()),
            Err(NotificationPrefsError::Invalid(_))
        ));
        assert_eq!(
            NotificationPrefs::load_or_default(dir.path()),
            NotificationPrefs::default()
        );
    }

    /// I1: the levels of deleted channels and of a closed conversation
    /// are dropped; the others are kept.
    #[test]
    fn deleted_places_lose_their_level() {
        let mut prefs = NotificationPrefs::default();
        let address = "a.example:7443";
        for place in [5, 6] {
            prefs.set(
                address,
                Setting::Place(PlaceKind::Channel, id(place)),
                Level::Nothing,
            );
        }
        prefs.set(
            address,
            Setting::Place(PlaceKind::Conversation, id(9)),
            Level::Nothing,
        );
        assert!(prefs.keep_channels(address, |channel| channel == id(6)));
        assert!(!prefs.keep_channels(address, |channel| channel == id(6)));
        let levels = prefs.levels(address);
        assert_eq!(levels.own(id(5), PlaceKind::Channel), None);
        assert_eq!(levels.own(id(6), PlaceKind::Channel), Some(Level::Nothing));
        assert!(prefs.drop_conversation(address, id(9)));
        assert!(!prefs.drop_conversation(address, id(9)));
        assert!(!prefs.keep_channels("b.example:7443", |_| false));
    }
}
