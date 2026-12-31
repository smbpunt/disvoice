//! The table of `shown`: every message that names a place, on a channel
//! of the layout (kept) and on a conversation (dropped); the snapshot and
//! the search results stripped; the events of a conversation dropped;
//! no link preview printed (F383).

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelInfo, ChannelKind, ChannelName, DirectPeer, DirectPeers,
    HistoryMode, Id, PeerMessages, Position, RolesView, ServerAccess, ServerMessage, ServerName,
    ServerSnapshot, UnreadCount,
};
use serde_json::{Value, json};

use super::shown;

/// The layout: channel 1. Place 9 is a conversation.
pub(crate) const CHANNEL: u64 = 1;
const CONVERSATION: u64 = 9;

pub(crate) fn layout() -> Vec<ChannelInfo> {
    vec![ChannelInfo {
        id: Id::new(CHANNEL).unwrap(),
        category_id: None,
        name: ChannelName::new("accueil").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::default(),
        audience: ChannelAudience::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }]
}

pub(crate) fn chat_message(place: u64) -> Value {
    json!({"id": 5, "channel_id": place, "author_id": 2, "author_role": 2, "author_nickname": "plume",
        "author_avatar": null, "kind": "text", "body": "texte", "attachments": [],
        "mention_spans": [],
        "created_at": 1, "edited_at": null, "mentions": {"kind": "users", "users": []},
        "reply": null, "pin": "unpinned", "link_preview": null})
}

/// Each server message that names a place, in `place`.
fn placed(place: u64) -> Vec<Value> {
    vec![
        json!({"type": "message_created", "message": chat_message(place)}),
        json!({"type": "message_edited", "message": chat_message(place)}),
        json!({"type": "message_deleted", "channel_id": place, "message_id": 5}),
        json!({"type": "history", "channel_id": place, "messages": [chat_message(place)],
            "older": "complete", "newer": "complete", "reactions": [], "pins": []}),
        json!({"type": "reaction_changed", "channel_id": place, "message_id": 5,
            "emoji": "🎉", "user_id": 3, "change": "added", "count": 1}),
        json!({"type": "reaction_cleared", "channel_id": place, "message_id": 5,
            "emoji": "🎉"}),
        json!({"type": "message_pinned", "channel_id": place, "message_id": 5}),
        json!({"type": "message_unpinned", "channel_id": place, "message_id": 5}),
        json!({"type": "pins", "channel_id": place, "messages": [chat_message(place)],
            "state": "complete"}),
        json!({"type": "history_reset", "channel_id": place}),
    ]
}

/// A preview, its texts and its link recognisable in a printed line.
pub(crate) fn preview() -> Value {
    json!({"url": "https://site-cite.fr/page-secrete", "address": "https://site-cite.fr/page-secrete",
        "host": "site-cite.fr", "content": {"kind": "page", "site_name": "nom-du-site",
            "title": "titre-d-apercu", "description": "description-d-apercu",
            "thumbnail": null}})
}

/// `chat_message` of `place` carrying `preview()`.
pub(crate) fn previewed(place: u64) -> Value {
    let mut message = chat_message(place);
    message["link_preview"] = preview();
    message
}

/// The events of a preview, in `place`.
fn preview_events(place: u64) -> Vec<Value> {
    vec![
        json!({"type": "link_preview_added", "channel_id": place, "message_id": 5,
            "preview": preview()}),
        json!({"type": "link_preview_removed", "channel_id": place, "message_id": 5}),
        json!({"type": "link_preview_moderated", "channel_id": place, "message_id": 5}),
    ]
}

pub(crate) fn message(frame: Value) -> ServerMessage {
    serde_json::from_value(frame.clone()).unwrap_or_else(|error| panic!("{error}: {frame}"))
}

/// A message on a conversation is dropped; the same on the channel is
/// kept as it is (the witness).
#[test]
fn a_place_outside_the_layout_is_dropped() {
    let layout = layout();
    for (outside, inside) in placed(CONVERSATION).into_iter().zip(placed(CHANNEL)) {
        assert_eq!(shown(message(outside.clone()), &layout), None, "{outside}");
        let kept = message(inside.clone());
        assert_eq!(shown(kept.clone(), &layout), Some(kept), "{inside}");
    }
}

/// The events of a conversation are dropped, whatever they carry.
#[test]
fn the_events_of_a_conversation_are_dropped() {
    let participant = json!({"user_id": 2, "nickname": "plume", "avatar": null,
        "joined_at": 1, "seen": null});
    let frames = [
        json!({"type": "typing", "channel_id": CONVERSATION, "user_id": 2}),
        json!({"type": "read_receipt", "channel_id": CONVERSATION, "user_id": 2,
            "message_id": 5}),
        json!({"type": "conversation_updated", "channel_id": CONVERSATION,
            "name": "groupe-confidentiel", "manager": 2, "participants": [participant],
            "state": "open", "change": {"kind": "left", "user_id": 3}}),
        json!({"type": "conversation_closed", "channel_id": CONVERSATION}),
    ];
    for frame in frames {
        assert_eq!(shown(message(frame.clone()), &layout()), None, "{frame}");
    }
}

fn unread(place: u64) -> UnreadCount {
    UnreadCount {
        channel_id: Id::new(place).unwrap(),
        count: 2,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    }
}

/// What a server that has only the first role tells a visitor.
fn roles() -> RolesView {
    let value = json!({
        "list": [{"id": 1, "name": "Admin", "color": "gray", "kind": "admin"}],
        "access": {"kind": "member", "rights": [], "may_give": []},
    });
    serde_json::from_value(value).unwrap()
}

pub(crate) fn snapshot() -> ServerSnapshot {
    let peer = DirectPeer {
        user_id: Id::new(2).unwrap(),
        messages: PeerMessages::new(3).unwrap(),
    };
    ServerSnapshot {
        playbacks: Vec::new(),
        roles: roles(),
        name: ServerName::new("Test").unwrap(),
        access: ServerAccess::Public,
        default_bitrate: Bitrate::DEFAULT,
        categories: Vec::new(),
        channels: layout(),
        users: Vec::new(),
        voice_states: Vec::new(),
        unread: vec![unread(CHANNEL), unread(CONVERSATION)],
        shares: Vec::new(),
        webcams: Vec::new(),
        video_limits: disvoice_protocol::VideoLimits::default(),
        priority_attenuation_percent: disvoice_protocol::PriorityAttenuation::DEFAULT,
        file_limits: disvoice_protocol::FileLimits::default(),
        gif_library: disvoice_protocol::GifLibraryState::default(),
        storage_alert: disvoice_protocol::StorageAlert::None,
        member_count: disvoice_protocol::MemberCount::new(3).unwrap(),
        profile_features: disvoice_protocol::ProfileFeatures::default(),
        photo: None,
        theme: None,
        features: disvoice_protocol::ServerFeatures::default(),
        direct_peers: DirectPeers::new(vec![peer]).unwrap(),
    }
}

/// `view_refreshed` keeps the unread of the channel only, and no peer of
/// direct messages.
#[test]
fn a_refreshed_view_loses_its_conversations() {
    let refreshed = ServerMessage::ViewRefreshed { server: snapshot() };
    let Some(ServerMessage::ViewRefreshed { server }) = shown(refreshed, &layout()) else {
        panic!("view_refreshed kept");
    };
    assert_eq!(server.unread, vec![unread(CHANNEL)]);
    assert_eq!(server.direct_peers, DirectPeers::default());
    assert_eq!(server.channels, layout(), "the rest stays");
}

/// Search results keep the messages of the channels only.
#[test]
fn search_results_keep_the_channels_only() {
    let frame = json!({"type": "search_results", "state": "complete",
        "messages": [chat_message(CONVERSATION), chat_message(CHANNEL)]});
    let Some(ServerMessage::SearchResults { messages, .. }) = shown(message(frame), &layout())
    else {
        panic!("search_results kept");
    };
    let places: Vec<u64> = messages
        .iter()
        .map(|found| found.channel_id.get())
        .collect();
    assert_eq!(places, [CHANNEL]);
}

/// The settings of the link previews name no place: kept.
#[test]
fn link_preview_settings_are_kept() {
    let settings = message(json!({"type": "link_preview_settings", "state": "enabled",
        "allowed_domains": [], "blocked_domains": ["a.fr"]}));
    assert_eq!(shown(settings.clone(), &layout()), Some(settings));
}

/// F383: the events of a preview are dropped, on a channel as on a
/// conversation.
#[test]
fn the_events_of_a_preview_are_dropped() {
    for place in [CHANNEL, CONVERSATION] {
        for frame in preview_events(place) {
            assert_eq!(shown(message(frame.clone()), &layout()), None, "{frame}");
        }
    }
}

/// F383: every message of the channel that carries a preview is printed
/// as the same message without it.
#[test]
fn a_message_is_printed_without_its_preview() {
    let carrying_preview = |frame: Value| {
        frame.to_string().replace(
            &chat_message(CHANNEL).to_string(),
            &previewed(CHANNEL).to_string(),
        )
    };
    let frames = [
        json!({"type": "message_created", "message": chat_message(CHANNEL)}),
        json!({"type": "message_edited", "message": chat_message(CHANNEL)}),
        json!({"type": "history", "channel_id": CHANNEL, "messages": [chat_message(CHANNEL)],
            "older": "complete", "newer": "complete", "reactions": [], "pins": []}),
        json!({"type": "pins", "channel_id": CHANNEL, "messages": [chat_message(CHANNEL)],
            "state": "complete"}),
        json!({"type": "search_results", "state": "complete",
            "messages": [chat_message(CHANNEL)]}),
    ];
    for plain in frames {
        let with_preview: Value = serde_json::from_str(&carrying_preview(plain.clone())).unwrap();
        assert_ne!(with_preview, plain, "the witness carries a preview");
        let printed = shown(message(with_preview), &layout()).unwrap();
        assert_eq!(
            Some(printed.clone()),
            shown(message(plain.clone()), &layout())
        );
        let printed = serde_json::to_string(&printed).unwrap();
        for secret in [
            "titre-d-apercu",
            "description-d-apercu",
            "nom-du-site",
            "site-cite.fr",
        ] {
            assert!(!printed.contains(secret), "{secret} in {printed}");
        }
    }
}

/// The start and the end of a priority speaker are not printed; a change
/// of the attenuation is, like the other settings of the server.
#[test]
fn only_the_attenuation_of_the_priority_events_is_printed() {
    for state in ["priority", "normal"] {
        let frame = json!({"type": "priority_speaker_changed", "user_id": 2,
            "channel_id": CHANNEL, "state": state});
        assert_eq!(shown(message(frame.clone()), &layout()), None, "{frame}");
    }
    let attenuation = message(json!({"type": "priority_attenuation_changed", "percent": 40}));
    assert_eq!(shown(attenuation.clone(), &layout()), Some(attenuation));
}
