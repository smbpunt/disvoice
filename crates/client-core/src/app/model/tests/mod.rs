//! Application model tests, without a network: the server state is a
//! table kept as the manager would keep it.

mod about;
mod admin;
mod admin_agreement;
mod admin_channels;
mod admin_member_groups;
mod admin_member_lists;
mod admin_member_roles;
mod admin_members;
mod admin_moves;
mod admin_names;
mod admin_page;
mod admin_page_away;
mod admin_page_escape;
mod admin_question;
mod admin_rights;
mod admin_roles;
mod admin_see_as;
mod admin_server_name;
mod admin_theme;
mod admin_theme_leaving;
mod admin_theme_sending;
mod alert_cues;
mod alert_memory;
mod alerts;
mod attach;
mod awake;
mod backdrop;
mod bubbles;
mod call;
mod call_chat;
mod call_follow;
mod channel_menus;
mod chat;
mod cue_settings;
mod desktop;
mod desktop_icon;
mod desktop_system;
mod direct;
mod duck;
mod focus_arrival;
mod formatting;
mod friends;
mod gesture_arm;
mod gesture_lines;
mod gesture_name;
mod gif_autoplay;
mod gifs;
mod harness;
mod history;
mod home;
mod home_calm;
mod home_clicks;
mod home_limits;
mod home_mentions;
mod identity;
mod interface;
mod invite;
mod jump;
mod launcher;
mod launcher_cameras;
mod launcher_menu;
mod launcher_settings;
mod library;
mod library_edit;
mod link_previews;
mod listen_only;
mod lost_rights;
mod member_card;
mod member_card_admin;
mod member_card_cross;
mod member_card_home;
mod member_card_name;
mod member_card_places;
mod member_card_steps;
mod mention_excerpts;
mod mention_spans;
mod mentions;
mod message_menu;
mod moderation;
mod mosaic;
mod navigation;
mod newer_server;
mod nickname;
mod nickname_colors;
mod nickname_views;
mod notes;
mod notices;
mod notifications;
mod outbox;
mod own_share;
mod photo_budget;
mod photo_card;
mod photo_changes;
mod photo_reports;
mod photo_settings;
mod photos;
mod picture_excerpts;
mod picture_motion;
mod pictures;
mod pin_events;
mod pin_requests;
mod pins;
mod pins_button;
mod playback;
mod playback_admin;
mod popups;
mod presence;
mod priority;
mod priority_settings;
mod priority_view;
mod profile_autosave;
mod profile_crossed;
mod profile_links;
mod profile_page;
mod profile_photo;
mod profile_photo_upload;
mod profile_reading;
mod reactions;
mod reactions_more;
mod reactors;
mod replies;
mod reply_counts;
mod reply_escape;
mod reveal;
mod save_as_place;
mod scope_settings;
mod search;
mod search_events;
mod search_follow;
mod select;
mod selection;
mod selection_places;
mod server_photo;
mod server_theme;
mod server_theme_image;
mod server_theme_screens;
mod server_tiles;
mod servers;
mod settings;
mod settings_page;
mod share;
mod share_back;
mod share_call;
mod share_change;
mod share_change_list;
mod share_cover;
mod share_link;
mod share_views;
mod share_watch;
mod share_window;
mod shortcuts;
mod sliders;
mod states;
mod storage;
mod storage_alert;
mod storage_cleanup;
mod storage_direct;
mod storage_limits;
mod storage_settings;
mod storage_stale;
mod theme_menu;
mod themes;
mod transfers;
mod unheard;
mod video_admin;
mod videos;
mod videos_shown;
mod viewer_keys;
mod visitor;
mod voice;
mod voice_audio;
mod voice_icons;
mod webcam;
mod webcam_admin;
mod webcam_ends;
mod webcam_failures;
mod webcam_large;
mod webcam_row;
mod webcams;
mod windows;

use std::sync::LazyLock;

use crate::state::Role;
use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelId, ChannelInfo, ChannelKind,
    ChannelName, ChatMessage, MessageBody, MessageId, Nickname, OnlineUser, Position, ServerAccess,
    ServerName, ServerSnapshot, Timestamp, UnreadCount, UserId, VoiceState,
};

use crate::app::command::Command;
use crate::app::intent::{Intent, Slider, TrackPoint};
use crate::app::themes::Themes;
use crate::connection::Welcome;
use crate::server_list::SavedServer;
pub(super) use harness::Harness;
use history::{history_anchor, history_request};
use member_card::open_card;
pub(super) use states::TestStates;

/// Identifier of the user on the test servers.
pub(super) const ME: u64 = 1;
/// Other user, present in the voice channel.
pub(super) const BOB: u64 = 2;
/// Text channel "discussion", in the category "Jeux", 2 unreads.
pub(super) const DISCUSSION: u64 = 1;
/// Voice channel "salon", in the category "Jeux".
pub(super) const SALON: u64 = 2;
/// Text channel "annonces", outside a category.
pub(super) const ANNONCES: u64 = 3;

/// The themes of Disvoice, read once for all the tests.
pub(super) fn themes() -> Themes {
    static THEMES: LazyLock<Themes> = LazyLock::new(|| Themes::load().unwrap());
    THEMES.clone()
}

pub(super) fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Click on a slider's bar at `permille` thousandths of its length
/// (R6); outside 0 to 1000, beyond an edge.
pub(super) fn slide(slider: Slider, permille: i32) -> Intent {
    Intent::Slide(slider, TrackPoint::new(permille, 1000).expect("barre"))
}

pub(super) fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

pub(super) fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

/// Message `id` from `author` in `channel_id`, at 13:05 on 27/11/2026 UTC.
pub(super) fn message(id: u64, channel_id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: message_id(id),
        channel_id: channel(channel_id),
        author_id: user(author),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new(if author == ME { "alice" } else { "bob" }).unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new(format!("message {id}")).unwrap(),
        ),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

fn channel_info(id: u64, category: Option<u64>, name: &str, kind: ChannelKind) -> ChannelInfo {
    ChannelInfo {
        id: channel(id),
        category_id: category.map(|id| CategoryId::new(id).unwrap()),
        name: ChannelName::new(name).unwrap(),
        kind,
        position: Position(0),
        history: disvoice_protocol::HistoryMode::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        can: crate::state::rights::fixtures::starting(Role::Member, kind.channel_type()),
        own_settings: None,
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }
}

fn category(id: u64, name: &str) -> CategoryInfo {
    CategoryInfo {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(name).unwrap(),
        position: Position(0),
        own_settings: None,
    }
}

/// Home of a server "name": "annonces" outside a category, "Jeux"
/// (discussion, voice room where bob is) and "Vide".
pub(super) fn welcome(name: &str, role: Role) -> Welcome {
    let online = |id, nickname: &str| OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    };
    let place = |id, category, name: &str, kind: ChannelKind| ChannelInfo {
        can: crate::state::rights::fixtures::starting(role, kind.channel_type()),
        ..channel_info(id, category, name, kind)
    };
    let voice = ChannelKind::Voice {
        bitrate: Bitrate::DEFAULT,
    };
    Welcome {
        user_id: user(ME),
        nickname: Nickname::new("alice").unwrap(),
        server: ServerSnapshot {
            roles: crate::state::role::fixtures::roles(role),
            playbacks: Vec::new(),
            webcams: Vec::new(),
            video_limits: disvoice_protocol::VideoLimits::default(),
            priority_attenuation_percent: disvoice_protocol::PriorityAttenuation::DEFAULT,
            file_limits: disvoice_protocol::FileLimits::default(),
            gif_library: disvoice_protocol::GifLibraryState::default(),
            storage_alert: disvoice_protocol::StorageAlert::None,
            member_count: Some(disvoice_protocol::MemberCount::new(12).unwrap()),
            profile_features: disvoice_protocol::ProfileFeatures::default(),
            photo: None,
            theme: None,
            features: disvoice_protocol::ServerFeatures::default(),
            direct_peers: disvoice_protocol::DirectPeers::default(),
            shares: Vec::new(),
            name: ServerName::new(name).unwrap(),
            access: ServerAccess::Public,
            categories: vec![category(1, "Jeux"), category(2, "Vide")],
            channels: vec![
                place(ANNONCES, None, "annonces", ChannelKind::Text),
                place(DISCUSSION, Some(1), "discussion", ChannelKind::Text),
                place(SALON, Some(1), "salon", voice),
            ],
            users: vec![online(ME, "alice"), online(BOB, "bob")],
            voice_states: vec![VoiceState {
                server_mute: disvoice_protocol::ServerMute::Unmuted,
                user_id: user(BOB),
                channel_id: channel(SALON),
                self_voice: disvoice_protocol::SelfVoice::Open,
                speech: disvoice_protocol::SpeechRight::Allowed,
            }],
            unread: vec![UnreadCount {
                mentions: 0,
                channel_id: channel(DISCUSSION),
                count: 2,
                everyone_mentions: 0,
                replies: 0,
            }],
        },
        file_token: disvoice_protocol::FileToken::from_bytes([7; 32]),
        direct_policy: disvoice_protocol::DirectPolicy::Everyone,
        blocked: disvoice_protocol::BlockedIds::default(),
    }
}

pub(super) fn saved(address: &str) -> SavedServer {
    SavedServer {
        address: address.parse().unwrap(),
        nickname: Nickname::new("alice").unwrap(),
    }
}
