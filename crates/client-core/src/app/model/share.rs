//! Screen share, interface side (F117–F125, F129): outgoing share (source
//! choice, announcement, permanent indicator, stop), watched share (only
//! one at a time, switching) and plain-words server refusal. The server decides
//! everything; this module holds the displayed state and returns the effects that the
//! engine's share chain executes ([`ShareCommand`]). The server's and the chain's
//! responses are in `share_events`; where the share is
//! watched (call view, window, fullscreen), in `share_viewer`.

use disvoice_protocol::{ChannelId, ClientMessage, ShareAudio, ShareSource, UserId};

use super::super::command::{Command, Purpose, ShareCommand, ShareRequest};
use super::super::intent::ShareIntent;
use super::super::states::ServerStates;
use super::super::viewer_window::WindowPlacement;
use super::AppModel;
use super::share_events::shares_in;
use super::share_viewer::ViewerPlace;
use crate::i18n::{ShareLabel, ShareText, Translated};
use crate::media::share::no_view;
use crate::media::{
    Definition, PickError, PickRequest, SendState, ShareQuality, ShareSupport, Smoothness,
    SourceOption,
};
use crate::servers::{ServerId, VoiceStatus};

/// Where the `screen` session lives: server and active voice channel.
pub(crate) type Place = (ServerId, ChannelId);

/// Outgoing share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// Rien.
    Idle,
    /// Source picker open.
    Picker(PickerStage),
    /// Source open, `start_share` sent: waiting for the `ack`.
    Announcing {
        source: ShareSource,
        audio: ShareAudio,
    },
    /// Announced and linked to the session: the image goes out (F117).
    Live {
        source: ShareSource,
        audio: ShareAudio,
        /// Key frames too big for the server's ceiling (F125).
        too_large: bool,
    },
}

/// Source picker step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickerStage {
    /// List of sources requested from the system.
    Loading,
    /// Sources of the picker drawn by the client (Windows).
    List(Vec<SourceOption>),
    /// The system has its own picker (macOS), not yet opened: the
    /// quality can still change (F121).
    SystemReady,
    /// Source being opened; `system`: chosen in the system
    /// picker (macOS), still open.
    Opening { system: bool },
}

/// Watched share: only one at a time (F120).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watching {
    /// Rien.
    None,
    /// `set_video_views` sent; `previous`: share watched before, resumed
    /// if the server refuses.
    Requested {
        sharer: UserId,
        previous: Option<UserId>,
    },
    /// Accepted: the image is decoded and shown.
    Viewing { sharer: UserId },
}

impl Watching {
    /// Share requested or watched.
    pub(crate) fn sharer(self) -> Option<UserId> {
        match self {
            Self::None => None,
            Self::Requested { sharer, .. } | Self::Viewing { sharer } => Some(sharer),
        }
    }
}

/// Response of the engine's share chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareEvent {
    /// Sources of the client's picker, or `None`: the system has its own.
    Listed(Option<Vec<SourceOption>>),
    /// Source opened and capture started, or choice failure.
    Opened(Result<(ShareSource, ShareAudio), PickError>),
    /// The announced share could not be linked to the session.
    BeginFailed(Translated),
    /// The accepted share cannot be decoded or shown.
    ViewFailed(Translated),
    /// The shared source stopped by itself (window closed).
    SourceEnded,
    /// New send state of the outgoing share (F125).
    SendState(SendState),
    /// The `screen` session is established.
    SessionUp,
    /// The `screen` session is lost (ICE, unacceptable SDP answer).
    SessionLost,
    /// Does a decoder exist (F129)? If not, watching is impossible.
    WatchSupport(bool),
}

/// Reopenings of the session in a row for a watched share.
pub(crate) const MAX_RETRIES: u32 = 3;

/// Screen share state.
#[derive(Debug, Clone)]
pub(crate) struct ShareModel {
    /// Is sharing possible on this system (F129)?
    pub(crate) support: ShareSupport,
    /// Does a decoder exist? If not, watching is impossible too.
    pub(crate) can_watch: bool,
    /// Quality chosen in the picker (F121).
    pub(crate) quality: ShareQuality,
    pub(crate) outgoing: Outgoing,
    pub(crate) watching: Watching,
    /// Where the share is watched: call view, window or fullscreen
    /// (F154, F185).
    pub(crate) viewer: ViewerPlace,
    /// Last place of the share window, kept on its closing.
    pub(crate) window_moved: Option<WindowPlacement>,
    /// Place of the `screen` session, as long as it can serve.
    pub(crate) place: Option<Place>,
    /// Reopenings of the session since the last established one.
    pub(crate) retries: u32,
}

impl Default for ShareModel {
    fn default() -> Self {
        Self {
            support: ShareSupport::Unavailable(crate::media::UnavailableReason::NotSupported),
            can_watch: false,
            quality: ShareQuality::default(),
            outgoing: Outgoing::Idle,
            watching: Watching::None,
            viewer: ViewerPlace::Call,
            window_moved: None,
            place: None,
            retries: 0,
        }
    }
}

impl ShareModel {
    /// The source picker is open.
    pub(crate) fn picker_open(&self) -> bool {
        matches!(self.outgoing, Outgoing::Picker(_))
    }

    /// Resolution and frame rate can still change (F121): the source
    /// is not yet chosen.
    pub(crate) fn quality_open(&self) -> bool {
        matches!(
            self.outgoing,
            Outgoing::Picker(
                PickerStage::Loading | PickerStage::List(_) | PickerStage::SystemReady
            )
        )
    }
}

/// Screen share request.
pub(super) fn request(server: ServerId, message: ClientMessage, why: ShareRequest) -> Command {
    Command::Request {
        server,
        message,
        purpose: Purpose::Share(why),
    }
}

impl AppModel {
    /// Availability of sharing on this system (F129), given at launch.
    pub(crate) fn set_share_support(&mut self, support: ShareSupport, can_watch: bool) {
        self.share.support = support;
        self.share.can_watch = can_watch;
    }

    /// Active voice where to share or watch: joined channel, connected
    /// server and established voice link.
    pub(crate) fn voice_place(&self, states: &dyn ServerStates) -> Option<Place> {
        let (server, channel) = states.active_voice()?;
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        (online && self.voice_linked(server, channel)).then_some((server, channel))
    }

    /// Voice link established in this channel: one can watch there.
    pub(crate) fn voice_linked(&self, server: ServerId, channel: ChannelId) -> bool {
        self.voice_links.get(&server) == Some(&VoiceStatus::Connected(channel))
    }

    pub(super) fn share_intent(
        &mut self,
        action: ShareIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ShareIntent::Open => self.open_picker(states),
            ShareIntent::Pick(index) => self.pick_source(index),
            ShareIntent::OpenSystemPicker => self.open_system_picker(),
            ShareIntent::ToggleDefinition => {
                if self.share.quality_open() {
                    let definition = &mut self.share.quality.definition;
                    *definition = match definition {
                        Definition::FullHd => Definition::Source,
                        Definition::Source => Definition::FullHd,
                    };
                }
                Vec::new()
            }
            ShareIntent::ToggleSmoothness => {
                if self.share.quality_open() {
                    let smoothness = &mut self.share.quality.smoothness;
                    *smoothness = match smoothness {
                        Smoothness::Standard => Smoothness::Fluid,
                        Smoothness::Fluid => Smoothness::Standard,
                    };
                }
                Vec::new()
            }
            ShareIntent::CancelPicker => self.cancel_picker(),
            ShareIntent::Stop => self.stop_own_share(states),
            ShareIntent::Watch(sharer) => self.watch_in_call(sharer, states),
            ShareIntent::StopWatching => self.stop_watching(),
            ShareIntent::StopOther(user) => self.stop_other(user, states),
            ShareIntent::ToggleFullscreen
            | ShareIntent::ExitFullscreen
            | ShareIntent::OpenWindow
            | ShareIntent::BringBack => self.move_viewer(action, states),
        }
    }

    /// "Share" (F117): only in an established voice, on a
    /// system that allows it (F129). The server judges the rest.
    fn open_picker(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if let ShareSupport::Unavailable(reason) = self.share.support {
            self.notice = Some(Translated::new(|lang| {
                ShareText::Unavailable(reason).text(lang)
            }));
            return Vec::new();
        }
        if self.share.outgoing != Outgoing::Idle {
            return Vec::new();
        }
        let Some(place) = self.voice_place(states) else {
            self.notice = Some(ShareLabel::JoinVoiceToShare.translated());
            return Vec::new();
        };
        self.share.place = Some(place);
        self.share.outgoing = Outgoing::Picker(PickerStage::Loading);
        vec![Command::Share(ShareCommand::ListSources)]
    }

    fn pick_source(&mut self, index: usize) -> Vec<Command> {
        let Outgoing::Picker(PickerStage::List(sources)) = &self.share.outgoing else {
            return Vec::new();
        };
        let Some(key) = sources.get(index).map(|source| source.key) else {
            return Vec::new();
        };
        self.share.outgoing = Outgoing::Picker(PickerStage::Opening { system: false });
        vec![Command::Share(ShareCommand::Open {
            request: PickRequest::Listed(key),
            quality: self.share.quality,
        })]
    }

    /// Opens the system picker with the chosen quality.
    fn open_system_picker(&mut self) -> Vec<Command> {
        if self.share.outgoing != Outgoing::Picker(PickerStage::SystemReady) {
            return Vec::new();
        }
        self.share.outgoing = Outgoing::Picker(PickerStage::Opening { system: true });
        vec![Command::Share(ShareCommand::Open {
            request: PickRequest::System(None),
            quality: self.share.quality,
        })]
    }

    /// Picker closed; a source being opened will be dropped, even
    /// if chosen later in the system picker (its answer is
    /// discarded): the user is never blocked behind the veil.
    pub(super) fn cancel_picker(&mut self) -> Vec<Command> {
        let Outgoing::Picker(stage) = &self.share.outgoing else {
            return Vec::new();
        };
        let opening = matches!(stage, PickerStage::Opening { .. });
        self.share.outgoing = Outgoing::Idle;
        if opening {
            vec![Command::Share(ShareCommand::Discard)]
        } else {
            Vec::new()
        }
    }

    /// "Stop" (F124): the capture stops right away, the server
    /// is notified.
    pub(super) fn stop_own_share(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let local = match self.share.outgoing {
            Outgoing::Announcing { .. } => ShareCommand::Discard,
            Outgoing::Live { .. } => ShareCommand::StopSending,
            Outgoing::Idle | Outgoing::Picker(_) => return Vec::new(),
        };
        self.share.outgoing = Outgoing::Idle;
        let mut commands = vec![Command::Share(local)];
        // `stop_share` only if the server is synchronized.
        let server = self.share.place.map(|(server, _)| server);
        if let Some((server, state)) = server.and_then(|id| Some((id, states.state(id)?))) {
            let stop = ClientMessage::StopShare {
                user_id: state.user_id(),
            };
            commands.push(request(server, stop, ShareRequest::Stop));
        }
        commands
    }

    /// "Watch" (F120): a share of the voice channel one is in; it
    /// replaces the one that was being watched.
    pub(super) fn watch(&mut self, sharer: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.voice_place(states) else {
            self.notice = Some(ShareLabel::JoinVoiceToWatch.translated());
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mine = sharer == state.user_id();
        if !self.share.can_watch || mine || !shares_in(state, channel, sharer) {
            return Vec::new();
        }
        if self.share.watching.sharer() == Some(sharer) {
            return Vec::new();
        }
        let previous = match self.share.watching {
            Watching::Viewing { sharer } => Some(sharer),
            Watching::Requested { previous, .. } => previous,
            Watching::None => None,
        };
        self.share.place = Some((server, channel));
        self.share.watching = Watching::Requested { sharer, previous };
        self.share.retries = 0;
        vec![Command::Share(ShareCommand::RequestWatch {
            server,
            sharer,
        })]
    }

    fn stop_watching(&mut self) -> Vec<Command> {
        let Some((server, _)) = self.share.place else {
            return Vec::new();
        };
        if self.share.watching == Watching::None {
            return Vec::new();
        }
        self.unwatched();
        vec![
            Command::Share(ShareCommand::Unwatch),
            request(server, no_view(), ShareRequest::Unwatch),
        ]
    }

    /// Nothing watched any more: the share window and fullscreen
    /// close (F154).
    pub(super) fn unwatched(&mut self) {
        self.share.watching = Watching::None;
        self.share.viewer = ViewerPlace::Call;
    }

    /// Stop of another's share by an admin (F124), from the displayed
    /// server's list; the server remains the only judge of the right.
    fn stop_other(&mut self, user: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if user == state.user_id() {
            return self.stop_own_share(states);
        }
        let known = state.shares().iter().any(|share| share.user_id == user);
        if state.role() != disvoice_protocol::Role::Admin || !known {
            return Vec::new();
        }
        let message = ClientMessage::StopShare { user_id: user };
        vec![request(server, message, ShareRequest::StopOther)]
    }
}
