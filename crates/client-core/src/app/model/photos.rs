//! Profile pictures in the model (F300, F301, F303, F311, F312): after
//! each action and event, the members the screen shows (`photo_wants`)
//! have their picture fetched by `GET /avatars/<id>`, through the
//! transfers of the engine, and kept in memory (`files::photos`). This is
//! the one place that decides which picture an avatar shows: none while
//! "Hide profile pictures" is ticked, nor on a server that disabled them,
//! nor before its bytes arrived, nor one whose identifier is not the one
//! the state gives at that place; the screen draws what the view gives.

use std::sync::Arc;

use disvoice_protocol::{AvatarId, FeatureState, ProfileEvent, UserId};

use super::super::command::Command;
use super::super::interface_prefs::ProfilePhotos;
use super::super::panels::profile::PhotoStage;
use super::super::states::ServerStates;
use super::AppModel;
use super::transfers::TransferEvent;
use crate::files::display::photo_fits;
use crate::files::photo_failures::FetchFailure;
use crate::files::photos::{Outcome, Pass, PhotoChange};
use crate::i18n::TransferWhy;
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Key of a profile picture in memory, for the screen: its server and its
/// identifier, which changes with each new picture (F300).
/// Made once per picture kept; shared, so that each screen copies it
/// without allocating.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PhotoKey(Arc<str>);

impl PhotoKey {
    pub(crate) fn of(server: ServerId, avatar: &AvatarId) -> Self {
        Self(format!("disvoice-avatar/{}/{}", server.0, avatar.as_str()).into())
    }

    /// Key of the picture `avatar` of the server `server` (F363).
    pub(crate) fn server(server: ServerId, avatar: &AvatarId) -> Self {
        Self(format!("disvoice-server-photo/{}/{}", server.0, avatar.as_str()).into())
    }

    /// Key of the preview of a chosen picture (F298), new for each one:
    /// drawn by the same avatar as the others.
    pub fn preview(ticket: u64) -> Self {
        Self(format!("disvoice-profile-preview/{ticket}").into())
    }

    /// The key as text; never contains `@`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Does `state` let its pictures be shown (F312)?
pub(crate) fn photos_enabled(state: &ServerState) -> bool {
    match state.profile_features().photos {
        FeatureState::Enabled => true,
        FeatureState::Disabled => false,
    }
}

impl AppModel {
    /// "Hide profile pictures" ticked or unticked (F301): ticked, every
    /// picture leaves memory and its fetch stops; unticked, the next
    /// settle fetches those shown.
    pub(crate) fn toggle_profile_photos(&mut self) -> Vec<Command> {
        let setting = self.interface.profile_photos.toggled();
        self.interface.profile_photos = setting;
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        self.files.photo_inputs = None;
        match setting {
            ProfilePhotos::Hidden => commands.extend(orders(self.files.photos.clear())),
            ProfilePhotos::Shown => {}
        }
        commands
    }

    /// After each action and event: the pictures follow the screen. A
    /// server left, or that disabled its pictures, drops them; the members
    /// shown have theirs fetched, the most important first, within the
    /// budget. Nothing happens when nothing that counts changed.
    pub(crate) fn settle_photos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.settle_server_photos(states);
        commands.extend(self.settle_member_photos(states));
        commands
    }

    /// The profile pictures follow the screen.
    fn settle_member_photos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        match self.interface.profile_photos {
            ProfilePhotos::Hidden => return orders(self.files.photos.clear()),
            ProfilePhotos::Shown => {}
        }
        let kept: Vec<ServerId> = self
            .slots
            .iter()
            .map(|slot| slot.id)
            .filter(|server| states.state(*server).is_none_or(photos_enabled))
            .collect();
        let mut changes = self
            .files
            .photos
            .retain_servers(|server| kept.contains(&server));
        let now = self.storage.clock.now();
        let inputs = self.photo_inputs(states);
        let same = self.files.photo_inputs.as_ref() == Some(&inputs);
        if same && !self.files.photos.needs_pass(now) {
            return orders(changes);
        }
        self.files.photo_inputs = Some(inputs);
        let open = |server| states.files_open(server);
        // Taken out while the wants borrow the rest of the model.
        let mut photos = std::mem::take(&mut self.files.photos);
        changes.extend(photos.want(&self.photo_wants(states), &Pass { now, open }));
        self.files.photos = photos;
        orders(changes)
    }

    /// A profile event: a member's new picture lets the former go at
    /// once, online or not (F303, F311).
    pub(super) fn profile_photo_event(
        &mut self,
        server: ServerId,
        event: &ProfileEvent,
    ) -> Vec<Command> {
        match event {
            ProfileEvent::AvatarChanged { user_id, avatar } => orders(
                self.files
                    .photos
                    .changed((server, *user_id), avatar.as_ref()),
            ),
            ProfileEvent::NicknameChanged { .. }
            | ProfileEvent::StatusChanged { .. }
            | ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::ProfileModerated { .. }
            | ProfileEvent::Profile { .. }
            | ProfileEvent::ProfileFeaturesChanged { .. }
            | ProfileEvent::MemberCountChanged { .. } => Vec::new(),
        }
    }

    /// A server event: whatever it changed, the next settle reads the
    /// screen again; a new session checks the pictures kept, and an open
    /// file session lets its server be asked again (F300).
    pub(crate) fn photo_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.files.photo_inputs = None;
        let photos = &mut self.files.photos;
        let server = event.server;
        let changes = match &event.kind {
            ServerEventKind::Synchronized => {
                self.server_photos.session_began(server);
                match states.state(server) {
                    Some(state) => photos.session_began(server, |user| {
                        state.online_user(user).map(|known| known.avatar.clone())
                    }),
                    None => Vec::new(),
                }
            }
            ServerEventKind::Status(ConnectionStatus::Connected) => {
                photos.resumed(server);
                Vec::new()
            }
            ServerEventKind::Status(_)
            | ServerEventKind::Message(_)
            | ServerEventKind::Voice(_) => Vec::new(),
        };
        orders(changes)
    }

    /// The outcome of the fetch of a profile picture; any other transfer
    /// is handed back. A failed picture is never asked for again from
    /// here: a lasting failure waits for the next session, a passing one
    /// for a later settle (F300).
    pub(crate) fn avatar_transfer(
        &mut self,
        event: TransferEvent,
    ) -> Result<Vec<Command>, TransferEvent> {
        match event {
            TransferEvent::PhotoFetched {
                server,
                avatar,
                bytes,
            } => Ok(self.avatar_fetched(server, &avatar, bytes)),
            TransferEvent::PhotoFetchFailed {
                server,
                avatar,
                why,
            } => {
                let now = self.storage.clock.now();
                let outcome = outcome(&why);
                Ok(orders(self.files.photos.ended(
                    (server, &avatar),
                    outcome,
                    now,
                )))
            }
            TransferEvent::Begun { .. }
            | TransferEvent::Sent { .. }
            | TransferEvent::UploadFailed { .. }
            | TransferEvent::Downloaded { .. }
            | TransferEvent::DownloadFailed { .. }
            | TransferEvent::Fetched { .. }
            | TransferEvent::FetchFailed { .. }
            | TransferEvent::GifFetched { .. }
            | TransferEvent::GifFetchFailed { .. }
            | TransferEvent::ThemeImage { .. } => Err(event),
        }
    }

    /// The bytes of a picture arrived: judged on their header first, a
    /// picture that is not one or too large is refused (P3) and its
    /// member keeps their initials until the next session.
    fn avatar_fetched(
        &mut self,
        server: ServerId,
        avatar: &AvatarId,
        bytes: Arc<[u8]>,
    ) -> Vec<Command> {
        let photos = &mut self.files.photos;
        if photo_fits(&bytes) {
            photos.arrived(server, avatar, bytes);
            return Vec::new();
        }
        tracing::info!("profile picture refused: not a picture an avatar may show");
        let now = self.storage.clock.now();
        let refused = Outcome::Failed(FetchFailure::Lasting);
        orders(photos.ended((server, avatar), refused, now))
    }

    /// The picture an avatar of `user` on `server` shows, once in memory:
    /// none while pictures are hidden (F301) or disabled by the server
    /// (F312), initials until it arrived (F300), and only the picture the
    /// state gives there: the online list's, otherwise `fallback` (the
    /// message's author, the profile read).
    pub(crate) fn photo_key(
        &self,
        state: &ServerState,
        (server, user): (ServerId, UserId),
        fallback: Option<&AvatarId>,
    ) -> Option<PhotoKey> {
        match self.interface.profile_photos {
            ProfilePhotos::Hidden => return None,
            ProfilePhotos::Shown => {}
        }
        if !photos_enabled(state) {
            return None;
        }
        let expected = match state.online_user(user) {
            Some(known) => known.avatar.as_ref(),
            None => fallback,
        }?;
        self.files.photos.shown((server, user), expected).cloned()
    }

    /// The picture my avatar of the "Profile" tab shows: the preview of
    /// the one I chose (F298), otherwise mine once in memory; none while
    /// pictures are hidden on this device (F301).
    pub(crate) fn my_photo_key(
        &self,
        state: Option<&ServerState>,
        server: ServerId,
        stage: &PhotoStage,
    ) -> Option<PhotoKey> {
        match self.interface.profile_photos {
            ProfilePhotos::Hidden => return None,
            ProfilePhotos::Shown => {}
        }
        match stage {
            PhotoStage::Preview(ticket, _) => Some(PhotoKey::preview(*ticket)),
            PhotoStage::Idle | PhotoStage::Preparing(_) | PhotoStage::Refused(_) => {
                state.and_then(|state| self.photo_key(state, (server, state.user_id()), None))
            }
        }
    }

    /// The pictures in memory, by key, for the screen's picture cache:
    /// the members' and the servers' (F363).
    pub(crate) fn photo_bytes(&self) -> Vec<(PhotoKey, Arc<[u8]>)> {
        match self.interface.profile_photos {
            ProfilePhotos::Hidden => return Vec::new(),
            ProfilePhotos::Shown => {}
        }
        self.files
            .photos
            .loaded()
            .map(|(key, bytes)| (key.clone(), Arc::clone(bytes)))
            .chain(self.server_photo_bytes())
            .collect()
    }

    /// Is a picture waiting to be tried again (F300)? The engine wakes the
    /// model meanwhile.
    pub(crate) fn photo_retry_waiting(&self) -> bool {
        self.files.photos.retry_waiting()
    }
}

/// How a fetch failed: the server busy or the network down is tried again
/// later; a picture refused or gone waits for the next session; the
/// session over (`401` included) pauses its server.
fn outcome(why: &TransferWhy) -> Outcome {
    match why {
        TransferWhy::Lost => Outcome::Lost,
        TransferWhy::Network => Outcome::Failed(FetchFailure::Passing),
        TransferWhy::Status(status) if *status >= 500 || *status == 429 => {
            Outcome::Failed(FetchFailure::Passing)
        }
        TransferWhy::Status(_)
        | TransferWhy::Refused(_)
        | TransferWhy::Disk
        | TransferWhy::NoFolder
        | TransferWhy::NoFreeName
        | TransferWhy::Changed
        | TransferWhy::Unreadable => Outcome::Failed(FetchFailure::Lasting),
    }
}

/// The fetches to start or stop, as commands.
fn orders(changes: Vec<PhotoChange>) -> Vec<Command> {
    changes.into_iter().map(Command::Photo).collect()
}
