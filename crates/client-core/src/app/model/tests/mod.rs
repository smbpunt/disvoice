//! Tests du modèle d'application, sans réseau : l'état des serveurs est une
//! table tenue comme le ferait le gestionnaire.

mod about;
mod admin;
mod alert_cues;
mod alert_memory;
mod alerts;
mod call;
mod call_chat;
mod call_follow;
mod chat;
mod formatting;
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
mod mentions;
mod message_menu;
mod moderation;
mod navigation;
mod pin_events;
mod pin_requests;
mod pins;
mod popups;
mod reactions;
mod reactions_more;
mod reactors;
mod replies;
mod reply_counts;
mod reply_escape;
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
mod voice;
mod voice_icons;

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelId, ChannelInfo, ChannelKind,
    ChannelName, ChatMessage, MessageBody, MessageId, Nickname, OnlineUser, Position, Role,
    ServerAccess, ServerMessage, ServerName, ServerSnapshot, Timestamp, UnreadCount, UserId,
    VoiceState,
};

use super::AppModel;
use crate::address::ServerAddress;
use crate::app::command::{Command, Origin};
use crate::app::intent::{Intent, Slider, TrackPoint};
use crate::app::states::ServerStates;
use crate::app::time::TimeZoneChoice;
use crate::app::view::{AppView, MainView, ServerView};
use crate::connection::Welcome;
use crate::fingerprint::Fingerprint;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Identifiant de l'utilisateur sur les serveurs de test.
pub(super) const ME: u64 = 1;
/// Autre utilisateur, présent dans le canal vocal.
pub(super) const BOB: u64 = 2;
/// Canal texte « discussion », dans la catégorie « Jeux », 2 non-lus.
pub(super) const DISCUSSION: u64 = 1;
/// Canal vocal « salon », dans la catégorie « Jeux ».
pub(super) const SALON: u64 = 2;
/// Canal texte « annonces », hors catégorie.
pub(super) const ANNONCES: u64 = 3;

pub(super) fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Clic sur la barre d'un curseur à `permille` millièmes de sa longueur
/// (R6) ; hors de 0 à 1000, au-delà d'un bord.
pub(super) fn slide(slider: Slider, permille: i32) -> Intent {
    Intent::Slide(slider, TrackPoint::new(permille, 1000).expect("barre"))
}

pub(super) fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

pub(super) fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

/// Message `id` de `author` dans `channel_id`, à 13:05 le 27/11/2026 UTC.
pub(super) fn message(id: u64, channel_id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: message_id(id),
        channel_id: channel(channel_id),
        author_id: user(author),
        author_nickname: Nickname::new(if author == ME { "alice" } else { "bob" }).unwrap(),
        body: MessageBody::new(format!("message {id}")).unwrap(),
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
    }
}

fn category(id: u64, name: &str) -> CategoryInfo {
    CategoryInfo {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(name).unwrap(),
        position: Position(0),
    }
}

/// Accueil d'un serveur « name » : « annonces » hors catégorie, « Jeux »
/// (discussion, salon vocal où se trouve bob) et « Vide ».
pub(super) fn welcome(name: &str, role: Role) -> Welcome {
    let online = |id, nickname: &str| OnlineUser {
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
        role: Role::Member,
    };
    let voice = ChannelKind::Voice {
        share: disvoice_protocol::SharePolicy::Everyone,
        bitrate: Bitrate::DEFAULT,
    };
    Welcome {
        user_id: user(ME),
        role,
        server: ServerSnapshot {
            share_max_bitrate: disvoice_protocol::VideoBitrate::DEFAULT,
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
    }
}

pub(super) fn saved(address: &str) -> SavedServer {
    SavedServer {
        address: address.parse().unwrap(),
        nickname: Nickname::new("alice").unwrap(),
    }
}

/// États des serveurs et canal vocal actif, tenus comme par le
/// gestionnaire.
#[derive(Default)]
pub(super) struct TestStates {
    pub(super) servers: HashMap<ServerId, ServerState>,
    pub(super) voice: Option<(ServerId, ChannelId)>,
    /// Empreintes enregistrées, par adresse.
    pub(super) pins: HashMap<ServerAddress, Fingerprint>,
}

impl ServerStates for TestStates {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        self.servers.get(&server)
    }

    fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        self.voice
    }

    fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.pins.get(address).copied()
    }
}

/// Modèle et états des serveurs, tenus comme par le moteur.
pub(super) struct Harness {
    pub(super) model: AppModel,
    pub(super) states: TestStates,
}

impl Harness {
    pub(super) fn new() -> Self {
        Self {
            model: AppModel::new(ServerList::default(), TimeZoneChoice::Fixed(0)),
            states: TestStates::default(),
        }
    }

    pub(super) fn intent(&mut self, intent: Intent) -> Vec<Command> {
        let commands = self.model.handle_intent(intent, &self.states);
        self.apply_local(&commands);
        self.model.sync_bodies(&self.states);
        commands
    }

    /// Clic sur la barre d'un curseur (R6) : appui à `permille` millièmes,
    /// puis relâchement ; les commandes des deux.
    pub(super) fn click(&mut self, slider: Slider, permille: i32) -> Vec<Command> {
        let mut commands = self.intent(slide(slider, permille));
        commands.extend(self.intent(Intent::ReleaseSlider(slider)));
        commands
    }

    /// Événement d'un serveur, appliqué d'abord à son état.
    pub(super) fn event(&mut self, server: ServerId, kind: ServerEventKind) -> Vec<Command> {
        if let ServerEventKind::Message(message) = &kind
            && let Some(state) = self.states.servers.get_mut(&server)
        {
            state.apply(message);
        }
        let commands = self
            .model
            .handle_event(&ServerEvent { server, kind }, &self.states);
        self.apply_local(&commands);
        // Comme le moteur avant chaque écran publié.
        self.model.sync_bodies(&self.states);
        commands
    }

    pub(super) fn message(&mut self, server: ServerId, message: ServerMessage) -> Vec<Command> {
        self.event(server, ServerEventKind::Message(message))
    }

    /// Serveur de la liste, connecté et synchronisé ; rend les effets de la
    /// synchronisation. Le client s'ouvre sur l'accueil (F150) : le premier
    /// serveur connecté est ensuite affiché comme par un clic dans « Vos
    /// serveurs », et les effets de ce clic sont rendus aussi.
    pub(super) fn connect(&mut self, id: u32, name: &str, role: Role) -> Vec<Command> {
        let first = self.model.slots.is_empty();
        let mut commands = self.connect_in_background(id, name, role);
        if first {
            commands.extend(self.intent(Intent::SelectServer(ServerId(id))));
        }
        commands
    }

    /// Serveur de la liste, connecté et synchronisé, sans rien changer à
    /// ce qui est affiché.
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
        self.event(server, ServerEventKind::Status(ConnectionStatus::Connected));
        self.states
            .servers
            .insert(server, ServerState::from_welcome(&welcome(name, role)));
        self.event(server, ServerEventKind::Synchronized)
    }

    pub(super) fn view(&self) -> AppView {
        self.model.view(&self.states)
    }

    /// Partie principale d'un serveur synchronisé.
    pub(super) fn server_view(&self) -> ServerView {
        match self.view().main {
            MainView::Server(server) => *server,
            other => panic!("serveur attendu, reçu {other:?}"),
        }
    }

    /// Effets locaux du moteur : le marquage comme lu et la page
    /// d'historique demandée touchent l'état tout de suite, le canal vocal
    /// actif suit les ordres du modèle (F07).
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

/// Requête de page d'historique vers le haut, s'il y en a une parmi les
/// effets, avec son `before` (`None` : `latest`).
pub(super) fn history_request(commands: &[Command]) -> Option<(ChannelId, Option<MessageId>)> {
    use disvoice_protocol::HistoryAnchor;
    history_anchor(commands).map(|(channel, anchor)| match anchor {
        HistoryAnchor::Latest => (channel, None),
        HistoryAnchor::Before { message_id } => (channel, Some(message_id)),
        other => panic!("ancre inattendue : {other:?}"),
    })
}

/// Page d'historique demandée parmi les effets, avec son ancre.
pub(super) fn history_anchor(
    commands: &[Command],
) -> Option<(ChannelId, disvoice_protocol::HistoryAnchor)> {
    commands.iter().find_map(|command| match command {
        Command::FetchHistory {
            channel, anchor, ..
        } => Some((*channel, *anchor)),
        _ => None,
    })
}
