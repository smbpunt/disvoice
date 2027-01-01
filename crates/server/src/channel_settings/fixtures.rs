//! Settings of the tests: those of a new server, those of a server open to
//! everyone, and channels apart.

use disvoice_protocol::{
    Bitrate, ChannelAction, ChannelFormatting, ChannelId, ChannelName, ChannelType, HistoryMode,
    Position, Retention,
};

use super::{DefaultSettings, Inherited, OwnSettings, PerAction, RoleList};
use crate::layout::ChannelDraft;
use crate::rights::fixtures::{EVERYONE, MEMBER, id};
use crate::server_info::{Layout, StoredChannel};

/// `[defaults]` section of the configuration file of a server open to everyone,
/// as [`open`] says; the integration tests read it too.
pub(crate) const OPEN_DEFAULTS: &str = include_str!("../../tests/open_defaults.toml");

/// That of a new server, as [`starting`] says.
pub(crate) const STARTING_DEFAULTS: &str = include_str!("../../tests/starting_defaults.toml");

/// List of these roles.
pub(crate) fn list(roles: &[u64]) -> RoleList {
    RoleList::new(roles.iter().copied().map(id)).unwrap()
}

fn eight_for(role: u64) -> DefaultSettings {
    DefaultSettings {
        allowed: PerAction::new(|action| match action {
            ChannelAction::MentionEveryone | ChannelAction::Control => list(&[]),
            ChannelAction::View
            | ChannelAction::Write
            | ChannelAction::React
            | ChannelAction::SendFiles
            | ChannelAction::Speak
            | ChannelAction::Share
            | ChannelAction::Webcam
            | ChannelAction::Launch => list(&[role]),
        }),
        ..DefaultSettings::default()
    }
}

/// Settings of a new server, as the migration writes them (F604).
pub(crate) fn starting() -> DefaultSettings {
    eight_for(MEMBER)
}

/// The same, open to everyone: what the tests that are not about the lists
/// start from.
pub(crate) fn open() -> DefaultSettings {
    eight_for(EVERYONE)
}

/// Settings with these lists of their own, and nothing else.
pub(crate) fn lists(lists: &[(ChannelAction, &[u64])]) -> OwnSettings {
    let mut own = OwnSettings::default();
    for (action, roles) in lists {
        *own.allowed.get_mut(*action) = Inherited::Own(list(roles));
    }
    own
}

/// A channel reserved to the admins.
pub(crate) fn reserved() -> OwnSettings {
    lists(&[(ChannelAction::View, &[])])
}

/// Every setting of its own, each list with these roles.
pub(crate) fn every_own(roles: &[u64]) -> OwnSettings {
    OwnSettings {
        allowed: PerAction::new(|_| Inherited::Own(list(roles))),
        history: Inherited::Own(HistoryMode::Full),
        formatting: Inherited::Own(ChannelFormatting::Disabled),
        keep_files: Inherited::Own(Retention::Days7),
        keep_messages: Inherited::Own(Retention::Days365),
        bitrate: Inherited::Own(Bitrate::from_kbps(128).unwrap()),
    }
}

/// Channel outside any category, named after its identifier.
pub(crate) fn channel(id: u64, channel_type: ChannelType, own: OwnSettings) -> StoredChannel {
    StoredChannel {
        id: ChannelId::new(id).unwrap(),
        category_id: None,
        name: ChannelName::new(format!("c{id}")).unwrap(),
        channel_type,
        position: Position(0),
        own,
    }
}

/// The same settings, with this history of its own.
pub(crate) fn with_history(own: OwnSettings, history: HistoryMode) -> OwnSettings {
    OwnSettings {
        history: Inherited::Own(history),
        ..own
    }
}

/// Text channel to create, whose history is read whole.
pub(crate) fn full_draft(name: &str, own: OwnSettings) -> ChannelDraft {
    ChannelDraft {
        category_id: None,
        name: ChannelName::new(name).unwrap(),
        channel_type: ChannelType::Text,
        position: Position(0),
        own: with_history(own, HistoryMode::Full),
    }
}

/// These channels on a server open to everyone.
pub(crate) fn open_layout(channels: Vec<StoredChannel>) -> Layout {
    Layout {
        defaults: open(),
        categories: Vec::new(),
        channels,
    }
}
