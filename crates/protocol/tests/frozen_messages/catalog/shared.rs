//! Short ways to write the validated values, and those found in many messages.

use disvoice_protocol::*;

/// Number of every request.
pub const REQUEST: RequestId = RequestId(12);

/// A moment; the next ones are some milliseconds later.
pub const MOMENT: i64 = 1_798_761_600_000;

pub fn text<R: TextRule>(value: &str) -> BoundedText<R> {
    BoundedText::new(value).unwrap()
}

pub fn int<R: RangeRule>(value: u64) -> BoundedInt<R> {
    BoundedInt::new(value).unwrap()
}

pub fn id<M>(value: u64) -> Id<M> {
    Id::new(value).unwrap()
}

pub fn ids<M>(values: &[u64]) -> Vec<Id<M>> {
    values.iter().map(|value| id(*value)).collect()
}

pub fn list<R: ListRule>(items: Vec<R::Item>) -> BoundedList<R> {
    BoundedList::new(items).unwrap()
}

pub fn later(milliseconds: i64) -> Timestamp {
    Timestamp(MOMENT + milliseconds)
}

pub fn emoji(value: &str) -> Emoji {
    Emoji::new(value).unwrap()
}

pub fn image(format: ImageFormat) -> FileKind {
    FileKind::Image {
        format,
        width: int(640),
        height: int(480),
    }
}

/// Each action, alone in its set: the set is written as a number, where each
/// action has its place.
pub const ACTIONS: [ChannelAction; 10] = [
    ChannelAction::View,
    ChannelAction::Write,
    ChannelAction::React,
    ChannelAction::SendFiles,
    ChannelAction::MentionEveryone,
    ChannelAction::Speak,
    ChannelAction::Share,
    ChannelAction::Webcam,
    ChannelAction::Launch,
    ChannelAction::Control,
];

pub const RETENTIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
];

pub const SERVER: SettingsScope = SettingsScope::Server;

pub fn in_category(category: u64) -> SettingsScope {
    SettingsScope::Category {
        category_id: id(category),
    }
}

pub fn in_channel(channel: u64) -> SettingsScope {
    SettingsScope::Channel {
        channel_id: id(channel),
    }
}

pub const COLORS: [RoleColor; 9] = [
    RoleColor::White,
    RoleColor::Blue,
    RoleColor::Green,
    RoleColor::Purple,
    RoleColor::Pink,
    RoleColor::Orange,
    RoleColor::Turquoise,
    RoleColor::Yellow,
    RoleColor::Gray,
];

pub const RIGHTS: [ServerRight; 7] = [
    ServerRight::ManageChannels,
    ServerRight::ModerateMessages,
    ServerRight::ModerateVoice,
    ServerRight::ManageMembers,
    ServerRight::GiveRoles,
    ServerRight::ManageGifs,
    ServerRight::SeeMembers,
];
