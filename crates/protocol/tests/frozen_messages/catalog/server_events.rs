//! Chat, reactions, pins, files, GIFs, storage and configuration.

use disvoice_protocol::{ServerMessage as M, *};

use super::Examples;
use super::chat::{full, plain, shapes};
use super::shared::*;

pub fn examples() -> Examples<M> {
    let mut all = chat();
    all.extend(pages());
    all.extend(reactions());
    all.extend(files());
    all.extend(storage());
    all.extend(alerts());
    all.extend(config());
    all
}

fn chat() -> Examples<M> {
    let shapes = shapes().into_iter();
    let mut all: Examples<M> = shapes
        .map(|(label, message)| (label, ServerMessage::MessageCreated { message }))
        .collect();
    let (channel_id, message_id) = (id(4), id(90));
    all.extend([
        ("", ServerMessage::MessageEdited { message: full(90) }),
        (
            "",
            ServerMessage::MessageDeleted {
                channel_id,
                message_id,
            },
        ),
        ("", ServerMessage::HistoryReset { channel_id }),
    ]);
    all
}

fn pages() -> Examples<M> {
    let channel_id = id(4);
    let reaction = |(emoji_text, own)| MessageReaction {
        message_id: id(90),
        emoji: emoji(emoji_text),
        count: ReactionCount(4),
        own,
    };
    let reactions = [("👍", OwnReaction::Reacted), ("🎉", OwnReaction::None)];
    let pins = |messages, state| ServerMessage::Pins {
        channel_id,
        messages,
        state,
    };
    vec![
        (
            "middle",
            ServerMessage::History(History {
                channel_id,
                messages: vec![plain(89), full(90)],
                older: HistoryState::More,
                newer: HistoryState::Complete,
                reactions: reactions.into_iter().map(reaction).collect(),
                pins: list(ids(&[90])),
            }),
        ),
        (
            "empty",
            ServerMessage::History(History {
                channel_id,
                messages: Vec::new(),
                older: HistoryState::Complete,
                newer: HistoryState::Complete,
                reactions: Vec::new(),
                pins: list(Vec::new()),
            }),
        ),
        ("more", pins(vec![full(90)], HistoryState::More)),
        ("none", pins(Vec::new(), HistoryState::Complete)),
        (
            "",
            ServerMessage::SearchResults {
                messages: vec![full(90), plain(89)],
                state: HistoryState::More,
            },
        ),
    ]
}

fn reactions() -> Examples<M> {
    let (channel_id, message_id, emoji) = (id(4), id(90), emoji("👍"));
    let changed = |change, count| ServerMessage::ReactionChanged {
        channel_id,
        message_id,
        emoji,
        user_id: id(7),
        change,
        count: ReactionCount(count),
    };
    vec![
        ("added", changed(ReactionChange::Added, 5)),
        ("removed", changed(ReactionChange::Removed, 0)),
        (
            "",
            ServerMessage::ReactionCleared {
                channel_id,
                message_id,
                emoji,
            },
        ),
        (
            "",
            ServerMessage::Reactors {
                message_id,
                emoji,
                users: vec![Reactor {
                    user_id: id(7),
                    nickname: text("camille"),
                }],
                total: ReactionCount(51),
            },
        ),
        (
            "",
            ServerMessage::MessagePinned {
                channel_id,
                message_id,
            },
        ),
        (
            "",
            ServerMessage::MessageUnpinned {
                channel_id,
                message_id,
            },
        ),
    ]
}

fn files() -> Examples<M> {
    let gifs = |next: Option<&str>| {
        ServerMessage::Gifs(GifPage {
            request_id: REQUEST,
            items: vec![GifItem {
                id: text("g12"),
                name: text("chat qui tombe"),
                size: int(123_456),
                width: int(320),
                height: int(240),
            }],
            next: next.map(text),
        })
    };
    let library = |state| ServerMessage::GifLibraryChanged { state };
    vec![
        (
            "",
            ServerMessage::UploadReady {
                request_id: REQUEST,
                upload_id: id(31),
            },
        ),
        ("more", gifs(Some("c34"))),
        ("last page", gifs(None)),
        (
            "",
            ServerMessage::FileLimitsChanged {
                limits: FileLimits {
                    max_file_bytes: int(20 * 1_048_576),
                },
            },
        ),
        ("enabled", library(GifLibraryState::Enabled)),
        ("disabled", library(GifLibraryState::Disabled)),
    ]
}

/// A different number everywhere: two fields mixed up would be seen.
fn report(limits: StorageLimits, total_quota_source: QuotaSource) -> M {
    ServerMessage::Storage(StorageReport {
        request_id: REQUEST,
        database_bytes: 1_001,
        files_bytes: 1_002,
        gif_library_bytes: 1_003,
        avatars_bytes: 1_004,
        server_photo_bytes: 1_005,
        server_theme_bytes: 1_006,
        link_previews_bytes: 1_007,
        direct_messages: DirectStorage {
            conversations: 21,
            messages: 22,
            files: 23,
            bytes: 24,
        },
        disk_free_bytes: 1_008,
        disk_total_bytes: 1_009,
        limits,
        total_quota_source,
        channels: vec![ChannelStorage {
            channel_id: id(4),
            messages: 31,
            files: 32,
            bytes: 33,
        }],
        largest: vec![StoredFile {
            file_id: id(41),
            channel_id: id(4),
            message_id: id(90),
            name: text("film.mkv"),
            size: int(900),
            author_nickname: text("camille"),
            created_at: later(0),
        }],
    })
}

fn storage() -> Examples<M> {
    let count = CleanupCount {
        messages: 340,
        files: 12,
        bytes: 5_000_000,
    };
    let cleanup = |target| CleanupReport {
        request_id: REQUEST,
        target,
        count,
    };
    let old = CleanupTarget::FilesOlderThan { days: int(30) };
    let limits = |total_quota_bytes, member_quota_bytes| StorageLimits {
        max_file_bytes: int(10 * 1_048_576),
        total_quota_bytes,
        member_quota_bytes,
        alert_percent: int(80),
    };
    vec![
        (
            "quotas",
            report(
                limits(Some(int(9_000_000_000)), Some(int(500_000_000))),
                QuotaSource::Environment,
            ),
        ),
        (
            "no quota",
            report(limits(None, None), QuotaSource::Settings),
        ),
        ("", ServerMessage::CleanupPlan(cleanup(old))),
        ("", ServerMessage::CleanupApplied(cleanup(old))),
    ]
}

fn alerts() -> Examples<M> {
    let alert = |alert| ServerMessage::StorageAlert { alert };
    let near = |quota, disk| {
        let near = NearLimit::new(quota, disk, int(80)).unwrap();
        alert(StorageAlert::NearLimit(near))
    };
    vec![
        ("none", alert(StorageAlert::None)),
        ("quota", near(Some(int(91)), None)),
        ("disk", near(None, Some(int(85)))),
    ]
}

fn config() -> Examples<M> {
    let revision = ConfigRevision::from_bytes([0xe5; 32]);
    let actions = [
        ChangeAction::Create,
        ChangeAction::Modify,
        ChangeAction::Delete,
        ChangeAction::Restart,
        ChangeAction::Expose,
    ];
    let changes = actions.map(|action| ConfigChange {
        action,
        summary: text("canal « accueil »"),
    });
    let changes = changes.to_vec();
    vec![
        (
            "",
            ServerMessage::Config(ConfigEvent::Config {
                toml: ConfigText::new("config_version = 3\n").unwrap(),
                revision,
            }),
        ),
        (
            "",
            ServerMessage::Config(ConfigEvent::ConfigPlan {
                revision,
                changes: changes.clone(),
            }),
        ),
        (
            "",
            ServerMessage::Config(ConfigEvent::ConfigApplied { revision, changes }),
        ),
    ]
}
