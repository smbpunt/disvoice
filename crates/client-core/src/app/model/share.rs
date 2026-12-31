//! Screen share, interface side (F117–F125, F129): outgoing share
//! (announcement, permanent indicator, stop) and plain-words server refusal;
//! what to share is chosen in `launcher`. The server decides
//! everything; this module holds the displayed state and returns the effects that the
//! engine's share chain executes ([`ShareCommand`]). The server's and the chain's
//! responses are in `share_events`; the watched videos, in `watched`,
//! `share_watch` and `video_follow`; where each is
//! watched (call view, window, fullscreen), in `share_viewer`.

use disvoice_protocol::{
    ChannelId, ClientMessage, ShareAudio, ShareEnd, ShareSource, UserId, ViewAudio,
};

use super::super::command::{Command, Purpose, ShareCommand, ShareRequest};
use super::super::intent::ShareIntent;
use super::super::states::ServerStates;
use super::AppModel;
use super::bubble_places::BubblePlaces;
use super::launcher_events::LauncherEvent;
use super::video_follow::VideoFollow;
use super::watched::WatchList;
use super::webcam_events::WebcamEvent;
use super::webcams_seen::WebcamsSeen;
use crate::audio::HeardShares;
use crate::i18n::Translated;
use crate::media::views::ViewList;
use crate::media::{
    SendState, ShareQuality, ShareSupport, SourceEnd, SourceKey, SourceTitle, VideoId,
};
use crate::servers::{ServerId, VoiceStatus};
use crate::state::rights::MemberGesture;

/// Where the `screen` session lives: server and active voice channel.
pub(crate) type Place = (ServerId, ChannelId);

/// Outgoing share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// Nothing.
    Idle,
    /// Source open, `start_share` sent: waiting for the `ack`.
    Announcing(SharedSource),
    /// Announced and linked to the session: the image goes out (F117).
    Live {
        shared: SharedSource,
        /// What is to replace it (F456), until the engine has done it: the
        /// share goes on as it is meanwhile.
        change: Option<SharedSource>,
        /// Key frames too big for the server's ceiling (F125).
        too_large: bool,
    },
}

impl Outgoing {
    /// The share whose image goes out.
    pub(crate) fn live(&self) -> Option<&SharedSource> {
        match self {
            Self::Idle | Self::Announcing(_) => None,
            Self::Live { shared, .. } => Some(shared),
        }
    }

    /// Same, or being announced.
    pub(crate) fn shared(&self) -> Option<&SharedSource> {
        match self {
            Self::Idle => None,
            Self::Announcing(shared) | Self::Live { shared, .. } => Some(shared),
        }
    }

    /// Every source that goes out or is about to.
    pub(super) fn sources(&self) -> impl Iterator<Item = &SharedSource> {
        let change = match self {
            Self::Idle | Self::Announcing(_) => None,
            Self::Live { change, .. } => change.as_ref(),
        };
        self.shared().into_iter().chain(change)
    }

    /// Is a change under way?
    pub(crate) fn is_changing(&self) -> bool {
        matches!(
            self,
            Self::Live {
                change: Some(_),
                ..
            }
        )
    }
}

/// Source of the outgoing share and its settings, to change them without
/// choosing it again (F458). Goes with the share: nothing of it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SharedSource {
    /// Its place in the list; `None`: chosen in the picker of the system.
    pub(crate) key: Option<SourceKey>,
    pub(crate) title: Option<SourceTitle>,
    pub(crate) source: ShareSource,
    pub(crate) sound: SentSound,
    pub(crate) quality: ShareQuality,
    /// The one asked for, that the limits of the server may have lowered.
    pub(crate) wanted: ShareQuality,
}

/// Sound of the outgoing share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SentSound {
    /// It goes out with the image.
    Sent,
    /// The user left it out (F454).
    LeftOut,
    /// The system does not capture it (F122).
    NotCaptured,
}

impl SentSound {
    /// What the server is told.
    pub(crate) fn audio(self) -> ShareAudio {
        match self {
            Self::Sent => ShareAudio::WithAudio,
            Self::LeftOut | Self::NotCaptured => ShareAudio::Silent,
        }
    }
}

/// My own share in the call view (F459): each new share starts shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OwnShare {
    /// Shown.
    #[default]
    Shown,
    /// Hidden by me, until I put it back.
    Hidden,
}

/// Response of the engine's share chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareEvent {
    /// Answer to the launcher.
    Launcher(LauncherEvent),
    /// The announced share could not be linked to the session.
    BeginFailed(Translated),
    /// This watched video cannot be decoded.
    ViewFailed(VideoId, Translated),
    /// The change asked for is made (F456).
    Changed,
    /// It could not be: the previous source goes on.
    ChangeRefused(Translated),
    /// The shared source stopped by itself.
    SourceEnded(SourceEnd),
    /// New send state of the outgoing share (F125).
    SendState(SendState),
    /// The `screen` session is established.
    SessionUp,
    /// The `screen` session is lost (ICE, unacceptable SDP answer).
    SessionLost,
    /// Does a decoder exist (F129)? If not, watching is impossible.
    WatchSupport(bool),
    /// What became of a camera.
    Webcam(WebcamEvent),
}

/// Reopenings of the session in a row, for the outgoing share, the webcam and
/// the watched one.
pub(crate) const MAX_RETRIES: u32 = 3;

/// Screen share state.
#[derive(Debug, Clone)]
pub(crate) struct ShareModel {
    /// Is sharing possible on this system (F129)?
    pub(crate) support: ShareSupport,
    /// Does a decoder exist? If not, watching is impossible too.
    pub(crate) can_watch: bool,
    pub(crate) outgoing: Outgoing,
    /// Is it shown in the call, for me alone (F459)?
    pub(crate) own: OwnShare,
    /// The menu of the share button is open (F458).
    pub(crate) menu: bool,
    /// Videos of the others one watches (F461).
    pub(crate) watched: WatchList,
    /// Where I moved the bubbles over them (F482).
    pub(super) bubbles: BubblePlaces,
    /// What I chose to see of the webcams of the channel (F478).
    pub(crate) webcams: WebcamsSeen,
    /// What is asked of the server for them.
    pub(crate) views: ViewList,
    /// What the chain and the rule of the versions follow.
    pub(super) follow: VideoFollow,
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
            outgoing: Outgoing::Idle,
            own: OwnShare::default(),
            menu: false,
            watched: WatchList::default(),
            bubbles: BubblePlaces::default(),
            webcams: WebcamsSeen::default(),
            views: ViewList::default(),
            follow: VideoFollow::default(),
            place: None,
            retries: 0,
        }
    }
}

impl ShareModel {
    /// Watched shares whose sound is received, each at its volume: the audio
    /// chain gives a lane to these only (F463).
    pub(crate) fn heard(&self) -> HeardShares {
        let views = self.views.wanted().as_slice().iter();
        let heard = views.filter(|view| view.audio == ViewAudio::On);
        HeardShares::new(heard.filter_map(|view| {
            let watched = self.watched.get(VideoId::of(view))?;
            Some((view.user_id, watched.volume))
        }))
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

    /// Does this system have cameras to offer, plugged in or not (F448)?
    pub(crate) fn set_cameras_here(&mut self, here: bool) {
        self.webcam.here = here;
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
            ShareIntent::Stop => self.stop_own_share(ShareEnd::Requested, states),
            ShareIntent::StopOther(user) => self.stop_other(user, states),
        }
    }

    /// "Stop" (F124): the capture stops right away, the server
    /// is told, with the reason the others will learn.
    pub(super) fn stop_own_share(
        &mut self,
        reason: ShareEnd,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.share.outgoing == Outgoing::Idle {
            return Vec::new();
        }
        self.share.outgoing = Outgoing::Idle;
        let mut commands = vec![Command::Share(ShareCommand::StopSending)];
        // `stop_share` only if the server is synchronized.
        let server = self.share.place.map(|(server, _)| server);
        if let Some((server, state)) = server.and_then(|id| Some((id, states.state(id)?))) {
            let stop = ClientMessage::StopShare {
                user_id: state.user_id(),
                reason,
            };
            commands.push(request(server, stop, ShareRequest::Stop));
        }
        commands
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
            return self.stop_own_share(ShareEnd::Requested, states);
        }
        let known = state.shares().iter().any(|share| share.user_id == user);
        if !state.may_on(user, MemberGesture::StopShare) || !known {
            return Vec::new();
        }
        let message = ClientMessage::StopShare {
            user_id: user,
            reason: ShareEnd::Requested,
        };
        vec![request(server, message, ShareRequest::StopOther)]
    }
}
