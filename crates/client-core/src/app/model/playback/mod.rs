//! The player of the videos of my voice channel (F530 to F536): whether there
//! is one, on screen or not, and what it is told. The rules are elsewhere:
//! [`video_plan`] says whether it plays, [`Viewer`] how it stays with the
//! others. The interface applies the [`PlayerCommand`]s.
//!
//! - [`facts`]: what it depends on.
//! - [`follow`]: what becomes of it after each action or event.
//! - [`page`]: what its page says.
//! - [`watching`]: the choice to watch, and its agreement.
//!
//! What I ask for everyone is in [`commands`] (written in the chat), [`search`]
//! (results of a title), [`orders`] (buttons and sliders) and [`together`]
//! (previews of the chat), what a launch became in [`launch`]; the queues, the
//! banners and the loss of the music, in [`queue`], the buttons of a whole queue
//! and its order in [`queue_orders`]; the way from a note to its video, in
//! [`see_video`]; the card of the music, in
//! [`card`]. [`share_sound`] keeps the player out of my own share; [`windows`]
//! says which window carries it, [`bar`] whether that of the fullscreen is
//! drawn. [`sound`] keeps the volume chosen.
//!
//! [`video_plan`]: crate::app::video_plan
//! [`PlayerCommand`]: crate::player::PlayerCommand

mod bar;
mod card;
mod commands;
mod facts;
mod follow;
mod launch;
mod orders;
mod page;
mod queue;
mod queue_orders;
mod search;
mod see_video;
mod share_sound;
mod sound;
mod together;
mod watching;
mod windows;

pub(crate) use card::MusicCard;
pub(crate) use queue::sees_queue;
pub(crate) use search::Search;
pub(crate) use together::{Together, shows_a_video};

use std::collections::HashMap;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, PlaybackCount, PlaybackEntryId, PlaybackMedia, PlaybackRequest,
};

use super::super::command::{Command, Purpose};
use super::super::intent::{PlaybackIntent, SharedSlider};
use super::super::playback::{FullscreenBar, Out, Viewer, ViewerSound};
use super::super::states::ServerStates;
use super::super::video_plan::PlayerRoom;
use super::super::viewer_window::WindowPlacement;
use super::AppModel;
use super::share_viewer::ViewerPlace;
use crate::player::{PlayerCommand, PlayerError, PlayerFault, PlayerId, PlayerMute, PlayerWindow};
use crate::servers::{ServerId, VoiceStatus};
use crate::state::playback::{HeardClock, PlayingNow};

/// Time between two questions to the page.
const POLL: Duration = Duration::from_millis(250);

/// The component of a player off the screen is freed after this time (F530).
const FREED_AFTER: Duration = Duration::from_secs(60);

/// A voice channel, and its server.
pub(crate) type Place = (ServerId, ChannelId);

/// The music of a voice channel, or its videos: each has its queue, its banner
/// and its buttons (F521).
pub(crate) type QueueOf = (Place, PlaybackMedia);

/// The web component of this system, as far as it is known (F538).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Component {
    /// Nothing says it cannot be used.
    #[default]
    Usable,
    /// It did not start once: perhaps a slow computer, tried again.
    Faltering,
    /// None on this computer.
    Missing,
    /// It did not start twice in a row, or cannot: not tried again before the
    /// next launch.
    NotStarting,
}

/// The player of the videos, and the choice to watch them.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlaybackModel {
    pub(crate) component: Component,
    /// "Watch" clicked without the agreement: the question is on screen.
    pub(crate) asked: Option<Place>,
    pub(crate) watch: Option<Watch>,
    /// Room of the player in each window, as the interface last told it.
    rooms: HashMap<PlayerWindow, PlayerRoom>,
    /// Last place of its separate window, until it closes (F535).
    moved: Option<WindowPlacement>,
    /// Players opened so far: the number of the last one.
    opened: u64,
    /// Seconds a jump takes here, learnt by the players before.
    lead: Option<f64>,
    /// The voice link was cut: the clock may be late.
    cut: bool,
    /// Commands of the chat whose request is not known to have left.
    written: Vec<launch::Written>,
    /// Number of the last one.
    ticket: u64,
    /// Launches without an answer, and the chat each comes from.
    launching: Vec<(u64, Place)>,
    /// Title searched for, or its results (F517).
    pub(crate) search: Option<Search>,
    /// The music of this channel is lost, and how many items went with it
    /// (F549).
    pub(crate) lost: Option<(Place, PlaybackCount)>,
    /// Sliders that hold for everyone, held or on their way.
    held: HashMap<SharedSlider, orders::Held>,
    /// "Empty the queue" was clicked: the question is in the queue (F562).
    pub(crate) clearing: Option<QueueOf>,
    /// Last button pressed among those a double click must not press twice.
    pressed: Option<(orders::Pressed, Instant)>,
    /// Muted in the player of YouTube: the next ones are too, until the client
    /// is closed (F526).
    mute: PlayerMute,
    /// The volume chosen there is not saved yet, last changed then.
    unsaved: Option<Instant>,
    /// The bar of the fullscreen, as long as it is open (F528).
    bar: Option<FullscreenBar>,
    /// The sound of my share while the player is heard.
    silence: share_sound::ShareSilence,
}

/// "Watch", for all the videos of this channel.
#[derive(Debug, Clone)]
pub(crate) struct Watch {
    place: Place,
    /// Call view, window or fullscreen (F535), for all of them too.
    shown_in: ViewerPlace,
    pub(crate) player: Option<Player>,
    /// The item that would not play here: not tried again by itself.
    pub(crate) failed: Option<(PlaybackEntryId, PlayerFault)>,
    /// The item I paused for myself alone, when its component was freed.
    alone: Option<PlaybackEntryId>,
    /// Item the server knows I watch.
    told: Option<PlaybackEntryId>,
}

/// The one player there is.
#[derive(Debug, Clone)]
pub(crate) struct Player {
    id: PlayerId,
    entry: PlaybackEntryId,
    /// The window it opened in.
    window: PlayerWindow,
    pub(crate) viewer: Viewer,
    /// Last clock given to the viewer.
    heard: HeardClock,
    sound: ViewerSound,
    /// Since when it is off the screen.
    hidden: Option<Instant>,
    /// The system wants a click in the player.
    pub(crate) needs_click: bool,
    /// Last question to the page.
    polled: Option<Instant>,
}

impl Player {
    fn poll_in(&self, now: Instant) -> Option<Duration> {
        if !self.viewer.wants_samples() {
            return None;
        }
        Some(self.polled.map_or(Duration::ZERO, |at| left(at, POLL, now)))
    }

    fn freed_in(&self, now: Instant) -> Option<Duration> {
        self.hidden.map(|since| left(since, FREED_AFTER, now))
    }
}

fn left(since: Instant, wait: Duration, now: Instant) -> Duration {
    wait.saturating_sub(now.saturating_duration_since(since))
}

fn player(command: PlayerCommand) -> Command {
    Command::Player(command)
}

/// A request of the player itself: refused, it says nothing.
fn request(server: ServerId, request: PlaybackRequest) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Playback(request),
        purpose: Purpose::Playback,
    }
}

impl AppModel {
    pub(super) fn playback_intent(
        &mut self,
        action: PlaybackIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let now = self.storage.clock.now();
        match action {
            PlaybackIntent::Watch => self.watch_playback(states),
            PlaybackIntent::Stop => self.stop_watching(),
            PlaybackIntent::Agree => self.agree(states),
            PlaybackIntent::Decline => {
                self.playback.asked = None;
                Vec::new()
            }
            PlaybackIntent::WithdrawAgreement => self.withdraw_agreement(),
            PlaybackIntent::Rejoin => self.with_viewer(|viewer| viewer.rejoin(now)),
            PlaybackIntent::Resynchronize => self.with_viewer(|viewer| viewer.resynchronize(now)),
            PlaybackIntent::Move(action) => self.move_player(action, states),
            PlaybackIntent::Room(window, room) => {
                self.playback.rooms.insert(window, room);
                self.follow_playback(states)
            }
            PlaybackIntent::Pointer(report) => {
                self.pointer_over_the_player(report);
                Vec::new()
            }
            PlaybackIntent::FullscreenKey => {
                self.key_over_the_player();
                Vec::new()
            }
            PlaybackIntent::MainWindowClosed => self.main_window_closed(states),
            PlaybackIntent::Player(id, event) => {
                let commands = self.player_said(id, event, states);
                // A report: nothing else follows it.
                self.follow_bar(states);
                commands
            }
            PlaybackIntent::PickResult(search, rank) => self.pick_result(search, rank, states),
            PlaybackIntent::CloseSearch => {
                self.close_results();
                Vec::new()
            }
            PlaybackIntent::DismissMusicLost => {
                self.playback.lost = None;
                Vec::new()
            }
            PlaybackIntent::SeeVideo(server, note) => self.see_video(server, note, states),
        }
    }

    /// What the system offers, read at launch (F538).
    pub(crate) fn set_player_support(&mut self, support: Result<(), PlayerError>) {
        self.playback.component = match support {
            Ok(()) => Component::Usable,
            Err(PlayerError::Missing) => Component::Missing,
            Err(PlayerError::Failed(why)) => {
                tracing::warn!("web component not usable: {why}");
                Component::NotStarting
            }
        };
    }

    /// Gives what the rules answer to the player and to the server.
    fn with_viewer(&mut self, act: impl FnOnce(&mut Viewer) -> Vec<Out>) -> Vec<Command> {
        let Some(watch) = &mut self.playback.watch else {
            return Vec::new();
        };
        let (server, _) = watch.place;
        let Some(open) = &mut watch.player else {
            return Vec::new();
        };
        let (id, entry_id) = (open.id, open.entry);
        let out = act(&mut open.viewer).into_iter();
        let commands = out.map(|out| match out {
            Out::Player(order) => player(PlayerCommand::Order(id, order)),
            Out::Control(action) => request(
                server,
                PlaybackRequest::ControlPlayback { entry_id, action },
            ),
            Out::Report(report) => {
                request(server, PlaybackRequest::ReportPlayback { entry_id, report })
            }
        });
        commands.collect()
    }

    /// The voice link is back after a cut: what arrived meanwhile may have
    /// waited on the way, a fresh position is asked for.
    pub(super) fn playback_link_changed(
        &mut self,
        server: ServerId,
        status: &VoiceStatus,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        match status {
            VoiceStatus::Interrupted(_) | VoiceStatus::Unreachable(_) => self.playback.cut = true,
            VoiceStatus::Left | VoiceStatus::Refused(..) => self.playback.cut = false,
            VoiceStatus::Joining(_) => {}
            VoiceStatus::Connected(channel) => {
                let was_cut = std::mem::take(&mut self.playback.cut);
                let playing = states.state(server)?.all_playing(*channel).next().is_some();
                let channel_id = *channel;
                return (was_cut && playing)
                    .then(|| request(server, PlaybackRequest::FetchPlayback { channel_id }));
            }
        }
        None
    }
}

/// What this queue plays.
fn playing(((server, channel), media): QueueOf, states: &dyn ServerStates) -> Option<&PlayingNow> {
    states.state(server)?.playing(channel, media)
}

/// The video this channel plays: the player follows nothing else.
pub(crate) fn video_of(place: Place, states: &dyn ServerStates) -> Option<&PlayingNow> {
    playing((place, PlaybackMedia::Video), states)
}
