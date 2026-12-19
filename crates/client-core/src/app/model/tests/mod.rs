//! Application model tests, without a network: the server state is a
//! table kept as the manager would keep it.

mod about;
mod admin;
mod alert_cues;
mod alert_memory;
mod alerts;
mod attach;
mod call;
mod call_chat;
mod call_follow;
mod chat;
mod cue_settings;
mod desktop;
mod desktop_system;
mod direct;
mod focus_arrival;
mod formatting;
mod gif_autoplay;
mod gifs;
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
mod library;
mod library_edit;
mod member_card;
mod member_card_admin;
mod member_card_cross;
mod member_card_home;
mod member_card_places;
mod member_card_steps;
mod mention_excerpts;
mod mention_spans;
mod mentions;
mod message_menu;
mod moderation;
mod navigation;
mod nickname;
mod nickname_views;
mod outbox;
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
mod popups;
mod presence;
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
mod search;
mod search_events;
mod search_follow;
mod servers;
mod settings;
mod settings_page;
mod share;
mod share_back;
mod share_call;
mod share_cover;
mod share_picker;
mod share_watch;
mod share_window;
mod shortcuts;
mod sliders;
mod states;
mod storage;
mod storage_alert;
mod storage_cleanup;
mod storage_limits;
mod storage_settings;
mod storage_stale;
mod transfers;
mod viewer_keys;
mod voice;
mod voice_audio;
mod voice_icons;

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelId, ChannelInfo, ChannelKind,
    ChannelName, ChatMessage, MessageBody, MessageId, Nickname, OnlineUser, Position, Role,
    ServerAccess, ServerMessage, ServerName, ServerSnapshot, Timestamp, UnreadCount, UserId,
    VoiceState,
};

use super::AppModel;
use crate::app::command::{Command, Origin};
use crate::app::intent::{Intent, Slider, TrackPoint};
use crate::app::time::TimeZoneChoice;
use crate::app::view::{AppView, MainView, ServerView};
use crate::connection::Welcome;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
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
        author_nickname: Nickname::new(if author == ME { "alice" } else { "bob" }).unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new(format!("message {id}")).unwrap(),
        ),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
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
        audience: disvoice_protocol::ChannelAudience::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }
}

fn category(id: u64, name: &str) -> CategoryInfo {
    CategoryInfo {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(name).unwrap(),
        position: Position(0),
    }
}

/// Home of a server "name": "annonces" outside a category, "Jeux"
/// (discussion, voice room where bob is) and "Vide".
pub(super) fn welcome(name: &str, role: Role) -> Welcome {
    let online = |id, nickname: &str| OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
        role: Role::Member,
        status: disvoice_protocol::Status::Online,
        avatar: None,
    };
    let voice = ChannelKind::Voice {
        share: disvoice_protocol::SharePolicy::Everyone,
        bitrate: Bitrate::DEFAULT,
    };
    Welcome {
        user_id: user(ME),
        nickname: Nickname::new("alice").unwrap(),
        role,
        server: ServerSnapshot {
            share_max_bitrate: disvoice_protocol::VideoBitrate::DEFAULT,
            file_limits: disvoice_protocol::FileLimits::default(),
            gif_library: disvoice_protocol::GifLibraryState::default(),
            storage_alert: disvoice_protocol::StorageAlert::None,
            member_count: disvoice_protocol::MemberCount::new(12).unwrap(),
            profile_features: disvoice_protocol::ProfileFeatures::default(),
            photo: None,
            features: disvoice_protocol::ServerFeatures::default(),
            direct_peers: disvoice_protocol::DirectPeers::default(),
            shares: Vec::new(),
            name: ServerName::new(name).unwrap(),
            access: ServerAccess::Public,
            default_bitrate: Bitrate::DEFAULT,
            categories: vec![category(1, "Jeux"), category(2, "Vide")],
            channels: vec![
                channel_info(ANNONCES, None, "annonces", ChannelKind::Text),
                channel_info(DISCUSSION, Some(1), "discussion", ChannelKind::Text),
                channel_info(SALON, Some(1), "salon", voice),
            ],
            users: vec![online(ME, "alice"), online(BOB, "bob")],
            voice_states: vec![VoiceState {
                server_mute: disvoice_protocol::ServerMute::Unmuted,
                user_id: user(BOB),
                channel_id: channel(SALON),
                self_voice: disvoice_protocol::SelfVoice::Open,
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
    }
}

pub(super) fn saved(address: &str) -> SavedServer {
    SavedServer {
        address: address.parse().unwrap(),
        nickname: Nickname::new("alice").unwrap(),
    }
}

/// Model and server states, kept as the engine keeps them.
pub(super) struct Harness {
    pub(super) model: AppModel,
    pub(super) states: TestStates,
}

impl Harness {
    /// The window in the foreground, as the interface says at opening.
    pub(super) fn new() -> Self {
        let mut model = AppModel::new(ServerList::default(), TimeZoneChoice::Fixed(0));
        model.desktop.foreground = true;
        Self {
            model,
            states: TestStates::default(),
        }
    }

    pub(super) fn intent(&mut self, intent: Intent) -> Vec<Command> {
        let commands = self.model.handle_intent(intent, &self.states);
        self.apply_local(&commands);
        self.model.sync_bodies(&self.states);
        commands
    }

    /// Click on a slider's bar (R6): press at `permille` thousandths,
    /// then release; the commands of both.
    pub(super) fn click(&mut self, slider: Slider, permille: i32) -> Vec<Command> {
        let mut commands = self.intent(slide(slider, permille));
        commands.extend(self.intent(Intent::ReleaseSlider(slider)));
        commands
    }

    /// Server event, applied first to its state.
    pub(super) fn event(&mut self, server: ServerId, kind: ServerEventKind) -> Vec<Command> {
        if let ServerEventKind::Message(message) = &kind
            && let Some(state) = self.states.servers.get_mut(&server)
        {
            state.apply(message);
        }
        // The file session opens with the connection, as in the manager.
        if let ServerEventKind::Status(status) = &kind {
            if *status == ConnectionStatus::Connected {
                self.states.open.insert(server);
            } else {
                self.states.open.remove(&server);
            }
        }
        let commands = self
            .model
            .handle_event(&ServerEvent { server, kind }, &self.states);
        self.apply_local(&commands);
        // Like the engine before each published screen.
        self.model.sync_bodies(&self.states);
        commands
    }

    pub(super) fn message(&mut self, server: ServerId, message: ServerMessage) -> Vec<Command> {
        self.event(server, ServerEventKind::Message(Box::new(message)))
    }

    /// Server of the list, connected and synchronized; returns the effects of
    /// the synchronization. The client opens on the home (F150): the first
    /// connected server is then displayed as by a click in "Your
    /// servers", and the effects of that click are returned too.
    pub(super) fn connect(&mut self, id: u32, name: &str, role: Role) -> Vec<Command> {
        let first = self.model.slots.is_empty();
        let mut commands = self.connect_in_background(id, name, role);
        if first {
            commands.extend(self.intent(Intent::SelectServer(ServerId(id))));
        }
        commands
    }

    /// Server of the list, connected and synchronized, without changing
    /// what is displayed.
    pub(super) fn connect_in_background(
        &mut self,
        id: u32,
        name: &str,
        role: Role,
    ) -> Vec<Command> {
        let server = ServerId(id);
        let address = format!("serveur{id}.example.org");
        self.model.saved.add(saved(&address));
        self.model
            .server_added(saved(&address), Origin::Saved, Ok(server));
        // As the link says it: `welcome`, then connected.
        self.states
            .servers
            .insert(server, ServerState::from_welcome(&welcome(name, role)));
        let mut commands = self.event(server, ServerEventKind::Synchronized);
        commands.extend(self.event(server, ServerEventKind::Status(ConnectionStatus::Connected)));
        commands
    }

    pub(super) fn view(&self) -> AppView {
        self.model.view(&self.states)
    }

    /// Main part of a synchronized server.
    pub(super) fn server_view(&self) -> ServerView {
        match self.view().main {
            MainView::Server(server) => *server,
            other => panic!("server expected, got {other:?}"),
        }
    }

    /// Local effects of the engine: marking as read and the requested history
    /// page touch the state right away, the active voice channel
    /// follows the model's orders (F07).
    pub(super) fn apply_local(&mut self, commands: &[Command]) {
        for command in commands {
            match command {
                Command::FetchHistory {
                    server,
                    channel,
                    anchor,
                } => {
                    if let Some(state) = self.states.servers.get_mut(server) {
                        state.history_requested(*channel, *anchor);
                    }
                }
                Command::MarkRead {
                    server,
                    channel,
                    message,
                } => {
                    if let Some(state) = self.states.servers.get_mut(server) {
                        state.mark_read(*channel, *message);
                    }
                }
                Command::JoinVoice { server, channel } => {
                    self.states.voice = Some((*server, *channel));
                }
                Command::LeaveVoice => self.states.voice = None,
                _ => {}
            }
        }
    }
}
