//! Measuring entry point of the pictures (T83, F240 to F242): the real
//! model on a thread of 200 messages, each with a 400 px thumbnail, JPEG
//! and PNG in turn, served from memory by a small engine. Only the
//! client's hidden `--measure-pictures` option starts it, in a binary
//! built with the `measure` feature. It connects nowhere and drops every
//! command but the history and the pictures: nothing of the user's is
//! saved. The client writes the figures to the `--measure-out` file.
//! The profile pictures (T114, F300) are measured on the same thread
//! written by 50 members, with their pictures or their initials.

mod assets;
mod photos;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use disvoice_protocol::{
    Attachment, Bitrate, ChannelAudience, ChannelFormatting, ChannelId, ChannelInfo, ChannelKind,
    ChannelName, ChatMessage, FileId, FileKind, FileLimits, FileName, FilePolicy, FileSize,
    FileToken, GifLibraryState, HistoryMode, HistoryState, ImageFormat, MemberCount, MentionSet,
    MessageId, Nickname, OnlineUser, PinState, PixelSize, Position, ProfileFeatures, Retention,
    Role, ServerAccess, ServerMessage, ServerName, ServerSnapshot, Status, StorageAlert,
    TextContent, Timestamp, UserId, VideoLimits,
};
use tokio::sync::{mpsc, watch};

use self::assets::{Assets, THREAD_LEN, WHOLE, is_gif, thumbnail_sides};
use super::AppHandle;
use super::share_videos::VideoPublisher;
use super::webcam::CameraImages;
use crate::address::ServerAddress;
use crate::app::command::{Command, Origin};
use crate::app::intent::Intent;
use crate::app::model::AppModel;
use crate::app::model::bodies::wakes::after_intent;
use crate::app::model::transfers::TransferEvent;
use crate::app::states::ServerStates;
use crate::app::themes::Themes;
use crate::app::time::TimeZoneChoice;
use crate::app::view::AppView;
use crate::connection::Welcome;
use crate::files::photos::PhotoChange;
use crate::fingerprint::Fingerprint;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;

/// What the measuring thread holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureCase {
    /// The thread, its thumbnails never served: the boxes without images.
    Witness,
    /// The thread and its thumbnails; its last image a 2560 px photo.
    Pictures,
    /// The thread, its last image an animated GIF.
    Gif,
    /// The thread written by 50 members, thumbnails never served, every
    /// avatar in initials: the witness of `Photos`.
    Initials,
    /// The same thread, each of the 50 members with a picture of 256 px.
    Photos,
}

/// The measuring server; `SelectServer` with it opens the thread.
pub const MEASURED_SERVER: ServerId = ServerId(1);
const SERVER: ServerId = MEASURED_SERVER;

/// The measuring server's state, kept as the manager would.
struct Table(Option<ServerState>);

impl ServerStates for Table {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        self.0.as_ref().filter(|_| server == SERVER)
    }

    fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        None
    }

    fn pinned(&self, _: &ServerAddress) -> Option<Fingerprint> {
        None
    }

    fn files_open(&self, server: ServerId) -> bool {
        server == SERVER
    }
}

/// Starts the measuring engine on `case`; to call inside a Tokio
/// runtime. The home is shown; `SelectServer` opens the thread. `None`
/// if its fixed server could not be built.
pub fn launch_measure(case: MeasureCase) -> Option<AppHandle> {
    let mut bench = Bench::new(case)?;
    let system_themes = bench.model.system_themes();
    let (publish, views) = watch::channel(Arc::new(bench.view()));
    let (intents, received) = mpsc::unbounded_channel();
    let (visits, requests) = mpsc::unbounded_channel();
    let (publisher, videos) = VideoPublisher::new();
    let (camera_images, cameras) = watch::channel(CameraImages::default());
    let (preview, launcher_preview) = watch::channel(Vec::new());
    let (own, own_videos) = watch::channel(Vec::new());
    let task = tokio::spawn(async move {
        // Kept open while the engine runs.
        let _open = (publisher, camera_images, preview, own, requests);
        bench.run(received, publish).await;
    });
    Some(AppHandle {
        intents,
        views,
        system_themes,
        videos,
        cameras,
        launcher_preview,
        own_videos,
        player: None,
        visits,
        task,
        #[cfg(test)]
        share_probe: mpsc::unbounded_channel().0,
        #[cfg(test)]
        sent_probe: crate::servers::SentProbe::default(),
        #[cfg(test)]
        unheard_probe: Arc::default(),
    })
}

struct Bench {
    case: MeasureCase,
    model: AppModel,
    table: Table,
    files: Vec<FileId>,
    assets: Option<Arc<Assets>>,
    /// Profile pictures served, by identifier.
    photos: HashMap<String, Arc<[u8]>>,
    /// Profile pictures the model asked for.
    photo_requests: usize,
    /// What the home asked for at the connection (the pictures of the
    /// friends online), to serve once the pictures are made: left without
    /// an answer, it would hold every place of the fetches.
    unserved: Vec<Command>,
}

impl Bench {
    fn new(case: MeasureCase) -> Option<Self> {
        let mut model = AppModel::new(
            ServerList::default(),
            TimeZoneChoice::Fixed(0),
            Themes::load().ok()?,
        );
        model.desktop.foreground = true;
        let mut table = Table(None);
        let saved = SavedServer {
            address: ServerAddress::new("mesure.invalid", 4433).ok()?,
            nickname: Nickname::new("alice").ok()?,
        };
        model.saved.add(saved.clone());
        model.server_added(saved, Origin::Saved, Ok(SERVER));
        let event = |kind| ServerEvent {
            server: SERVER,
            kind,
        };
        let connected = ServerEventKind::Status(ConnectionStatus::Connected);
        model.handle_event(&event(connected), &table);
        table.0 = Some(ServerState::from_welcome(&welcome(case)?));
        let unserved = model.handle_event(&event(ServerEventKind::Synchronized), &table);
        let files = (1..=THREAD_LEN)
            .filter_map(|id| FileId::new(id).ok())
            .collect();
        Some(Self {
            case,
            model,
            table,
            files,
            assets: None,
            photos: HashMap::new(),
            photo_requests: 0,
            unserved,
        })
    }

    fn view(&mut self) -> AppView {
        self.model.next_view(&self.table)
    }

    async fn run(
        mut self,
        mut received: mpsc::UnboundedReceiver<Intent>,
        publish: watch::Sender<Arc<AppView>>,
    ) {
        let (files, gif) = (self.files.clone(), self.case == MeasureCase::Gif);
        let made = tokio::task::spawn_blocking(move || Assets::make(&files, gif)).await;
        match made {
            Ok(Ok(assets)) => self.assets = Some(Arc::new(assets)),
            Ok(Err(error)) => tracing::error!("measuring pictures not made: {error}"),
            Err(error) => tracing::error!("measuring pictures not made: {error}"),
        }
        let case = self.case;
        match tokio::task::spawn_blocking(move || photos::make(case)).await {
            Ok(Ok(made)) => self.photos = made,
            Ok(Err(error)) => tracing::error!("measuring profile pictures not made: {error}"),
            Err(error) => tracing::error!("measuring profile pictures not made: {error}"),
        }
        self.serve_connection();
        while let Some(intent) = received.recv().await {
            let messages = after_intent(&intent);
            let commands = self.model.handle_intent(intent, &self.table);
            self.model.woken(messages, &commands);
            self.serve(commands);
            if publish.send(Arc::new(self.view())).is_err() {
                break;
            }
        }
    }

    /// Answers what the home asked for at the connection, the pictures made.
    fn serve_connection(&mut self) {
        let commands = std::mem::take(&mut self.unserved);
        self.serve(commands);
    }

    /// Answers what the model asks for: the history at once, the
    /// pictures from memory (never in the witness cases).
    fn serve(&mut self, commands: Vec<Command>) {
        let mut waiting = VecDeque::from(commands);
        while let Some(command) = waiting.pop_front() {
            if let Command::Photo(PhotoChange::Fetch(server, avatar)) = &command {
                self.photo_requests += 1;
                let Some(bytes) = self.photos.get(avatar.as_str()) else {
                    continue;
                };
                let fetched = TransferEvent::PhotoFetched {
                    server: *server,
                    avatar: avatar.clone(),
                    bytes: Arc::clone(bytes),
                };
                waiting.extend(self.model.transfer_event(fetched, &self.table));
                continue;
            }
            if let Command::FetchHistory {
                channel, anchor, ..
            } = command
            {
                let page = self.history(channel);
                if let Some(state) = self.table.0.as_mut() {
                    state.history_requested(channel, anchor);
                    state.apply(&page);
                }
                let event = ServerEvent {
                    server: SERVER,
                    kind: ServerEventKind::Message(Box::new(page)),
                };
                waiting.extend(self.model.handle_event(&event, &self.table));
            } else if let Command::Fetch(order) = command
                && matches!(self.case, MeasureCase::Pictures | MeasureCase::Gif)
                && let Some(bytes) = self
                    .assets
                    .as_ref()
                    .and_then(|a| a.get(&order.picture, order.part))
            {
                let fetched = TransferEvent::Fetched {
                    place: order.place,
                    picture: order.picture.clone(),
                    part: order.part,
                    bytes,
                };
                waiting.extend(self.model.transfer_event(fetched, &self.table));
            }
        }
    }

    /// The whole thread in one page, newest first.
    fn history(&self, channel: ChannelId) -> ServerMessage {
        let gif = self.case == MeasureCase::Gif;
        let mut messages: Vec<ChatMessage> = (0..THREAD_LEN)
            .zip(&self.files)
            .filter_map(|(index, file)| message(self.case, (channel, index), *file, gif))
            .collect();
        messages.reverse();
        ServerMessage::History {
            channel_id: channel,
            messages,
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
        }
    }
}

/// Message `index` (from 0) with its one image, announced 6.4 times its
/// thumbnail (2560 px on its longest side).
fn message(
    case: MeasureCase,
    (channel, index): (ChannelId, u64),
    file: FileId,
    gif: bool,
) -> Option<ChatMessage> {
    let (width, height) = thumbnail_sides(index);
    let (format, width, height) = if is_gif(index, gif) {
        (ImageFormat::Gif, 400, 300)
    } else if index + 1 == THREAD_LEN {
        (ImageFormat::Jpeg, WHOLE.0, WHOLE.1)
    } else {
        let format = match index % 2 {
            0 => ImageFormat::Jpeg,
            _ => ImageFormat::Png,
        };
        (format, width * 32 / 5, height * 32 / 5)
    };
    let extension = match format {
        ImageFormat::Gif => "gif",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Png | ImageFormat::Webp => "png",
    };
    let attachment = Attachment {
        id: file,
        name: FileName::new(format!("photo{}.{extension}", index + 1)).ok()?,
        size: FileSize::new(512 * 1024).ok()?,
        kind: FileKind::Image {
            format,
            width: PixelSize::new(u64::from(width)).ok()?,
            height: PixelSize::new(u64::from(height)).ok()?,
        },
    };
    let (author, nickname) = photos::author(case, index);
    Some(ChatMessage {
        mentions: MentionSet::none(),
        id: MessageId::new(index + 1).ok()?,
        channel_id: channel,
        author_id: UserId::new(author).ok()?,
        author_nickname: Nickname::new(nickname).ok()?,
        author_avatar: photos::avatar(case, author),
        content: TextContent::new(None, vec![attachment]).ok()?.into(),
        created_at: Timestamp(1_795_784_709_000 + i64::try_from(index).ok()? * 60_000),
        edited_at: None,
        pin: PinState::Unpinned,
        reply: None,
        link_preview: None,
    })
}

/// A server with one text channel, "mesure".
fn welcome(case: MeasureCase) -> Option<Welcome> {
    let me = UserId::new(1).ok()?;
    let channel = ChannelInfo {
        id: ChannelId::new(1).ok()?,
        category_id: None,
        name: ChannelName::new("mesure").ok()?,
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::default(),
        audience: ChannelAudience::default(),
        formatting: ChannelFormatting::Enabled,
        files: FilePolicy::default(),
        keep_files: Retention::default(),
        keep_messages: Retention::default(),
    };
    Some(Welcome {
        user_id: me,
        nickname: Nickname::new("alice").ok()?,
        role: Role::Member,
        server: ServerSnapshot {
            playbacks: Vec::new(),
            webcams: Vec::new(),
            video_limits: VideoLimits::default(),
            priority_attenuation_percent: disvoice_protocol::PriorityAttenuation::DEFAULT,
            file_limits: FileLimits::default(),
            gif_library: GifLibraryState::default(),
            storage_alert: StorageAlert::None,
            member_count: MemberCount::new(1).ok()?,
            profile_features: ProfileFeatures::default(),
            photo: None,
            theme: None,
            features: disvoice_protocol::ServerFeatures::default(),
            direct_peers: disvoice_protocol::DirectPeers::default(),
            shares: Vec::new(),
            name: ServerName::new("mesure").ok()?,
            access: ServerAccess::Public,
            default_bitrate: Bitrate::DEFAULT,
            categories: Vec::new(),
            channels: vec![channel],
            users: [OnlineUser {
                user_id: me,
                nickname: Nickname::new("alice").ok()?,
                role: Role::Member,
                status: Status::Online,
                avatar: None,
            }]
            .into_iter()
            .chain(photos::members(case))
            .collect(),
            voice_states: Vec::new(),
            unread: Vec::new(),
        },
        file_token: FileToken::from_bytes([7; 32]),
        direct_policy: disvoice_protocol::DirectPolicy::Everyone,
        blocked: disvoice_protocol::BlockedIds::default(),
    })
}
