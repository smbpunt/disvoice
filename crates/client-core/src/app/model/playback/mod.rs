//! The player of the videos of my voice channel (F530 to F536): whether there
//! is one, on screen or not, and what it is told. The rules are elsewhere:
//! [`video_plan`] says whether it plays, [`Viewer`] how it stays with the
//! others. The interface applies the [`PlayerCommand`]s.
//!
//! - [`facts`]: what it depends on.
//! - [`follow`]: what becomes of it after each action or event.
//!
//! What I ask for everyone is in [`commands`] (written in the chat) and
//! [`orders`] (buttons and sliders) and [`together`] (previews of the chat); the queue and the banner, in [`queue`].
//!
//! [`video_plan`]: crate::app::video_plan
//! [`PlayerCommand`]: crate::player::PlayerCommand

mod commands;
mod facts;
mod follow;
mod orders;
mod queue;
mod together;

pub(crate) use queue::sees_queue;
pub(crate) use together::{Together, shows_a_video};

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, PlaybackEntryId, PlaybackMedia, PlaybackRequest, PlaybackVolume,
};

use super::super::command::{Command, Purpose};
use super::super::intent::PlaybackIntent;
use super::super::interface_prefs::YoutubeAgreement;
use super::super::playback::{self, Out, Viewer};
use super::super::states::ServerStates;
use super::super::video_plan::PlayerRoom;
use super::AppModel;
use crate::player::{PlayerCommand, PlayerEvent, PlayerFault, PlayerId, PlayerOrder, PlayerVolume};
use crate::servers::{ServerId, VoiceStatus};
use crate::state::playback::{HeardClock, PlayingNow};

/// Time between two questions to the page.
const POLL: Duration = Duration::from_millis(250);

/// The component of a player off the screen is freed after this time (F530).
const FREED_AFTER: Duration = Duration::from_secs(60);

/// A voice channel, and its server.
type Place = (ServerId, ChannelId);

/// The player of the videos, and the choice to watch them.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlaybackModel {
    /// "Watch" clicked without the agreement: the question is on screen.
    pub(crate) asked: Option<Place>,
    pub(crate) watch: Option<Watch>,
    /// Room of the player in the call view.
    room: PlayerRoom,
    /// Players opened so far: the number of the last one.
    opened: u64,
    /// Seconds a jump takes here, learnt by the players before.
    lead: Option<f64>,
    /// The voice link was cut: the clock may be late.
    cut: bool,
    /// Last common volume heard, and of which channel: after a cut, the queue
    /// that carries it comes a moment later than the rest.
    common: Option<(Place, PlaybackVolume)>,
    /// Commands of the chat whose request is not known to have left.
    written: Vec<commands::Written>,
    /// Number of the last one.
    ticket: u64,
    /// Slider that holds for everyone, held or on its way.
    held: Option<orders::Held>,
    /// Last "Next" or "Remove" pressed.
    pressed: Option<(orders::Pressed, Instant)>,
}

/// "Watch", for the whole queue of this channel.
#[derive(Debug, Clone)]
pub(crate) struct Watch {
    place: Place,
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
    pub(crate) viewer: Viewer,
    /// Last clock given to the viewer.
    heard: HeardClock,
    volume: PlayerVolume,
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

    /// Before it is ready, the page would lose the order: it is given then.
    fn set_volume(&mut self, volume: PlayerVolume) -> Option<Command> {
        if self.volume == volume || !self.viewer.is_ready() {
            return None;
        }
        self.volume = volume;
        let order = PlayerOrder::SetVolume(volume);
        Some(player(PlayerCommand::Order(self.id, order)))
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
            PlaybackIntent::WithdrawAgreement => {
                self.interface.youtube = YoutubeAgreement::NotGiven;
                let mut commands = vec![Command::SaveInterface(self.interface.clone())];
                commands.extend(self.stop_watching());
                commands
            }
            PlaybackIntent::Rejoin => self.with_viewer(|viewer| viewer.rejoin(now)),
            PlaybackIntent::Resynchronize => self.with_viewer(|viewer| viewer.resynchronize(now)),
            PlaybackIntent::Room(room) => {
                self.playback.room = room;
                self.follow_playback(states)
            }
            PlaybackIntent::Player(id, event) => self.player_said(id, event, states),
        }
    }

    /// F530: nothing opens without this click; F531: nor without the
    /// agreement.
    fn watch_playback(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(place) = self.voice_place(states) else {
            return Vec::new();
        };
        if video_of(place, states).is_none() {
            return Vec::new();
        }
        match self.interface.youtube {
            YoutubeAgreement::NotGiven => {
                self.playback.asked = Some(place);
                Vec::new()
            }
            YoutubeAgreement::Given => {
                let watched = self.playback.watch.as_mut();
                match watched.filter(|watch| watch.place == place) {
                    // Clicked again after a failure: tried again.
                    Some(watch) => watch.failed = None,
                    None => {
                        self.playback.watch = Some(Watch {
                            place,
                            player: None,
                            failed: None,
                            alone: None,
                            told: None,
                        });
                    }
                }
                self.follow_playback(states)
            }
        }
    }

    fn agree(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(asked) = self.playback.asked.take() else {
            return Vec::new();
        };
        self.interface.youtube = YoutubeAgreement::Given;
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        // The channel may have been left with the question open.
        if self.voice_place(states) == Some(asked) {
            commands.extend(self.watch_playback(states));
        }
        commands
    }

    fn stop_watching(&mut self) -> Vec<Command> {
        let mut commands = self.close_player();
        if let Some(mut watch) = self.playback.watch.take() {
            commands.extend(watch.tell(None));
        }
        commands
    }

    /// Frees the component; the choice to watch stays.
    fn close_player(&mut self) -> Vec<Command> {
        let watch = self.playback.watch.as_mut();
        let Some(closed) = watch.and_then(|watch| watch.player.take()) else {
            return Vec::new();
        };
        self.playback.lead = Some(closed.viewer.lead());
        if let Some(watch) = &mut self.playback.watch {
            let alone = closed.viewer.following() == playback::Following::Alone;
            watch.alone = alone.then_some(closed.entry);
        }
        vec![player(PlayerCommand::Close(closed.id))]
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

    /// The page says something; one of a player already closed is ignored.
    fn player_said(
        &mut self,
        id: PlayerId,
        event: PlayerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let watch = self.playback.watch.as_mut();
        let open = watch.and_then(|watch| watch.player.as_mut());
        let Some(open) = open.filter(|open| open.id == id) else {
            return Vec::new();
        };
        let now = self.storage.clock.now();
        match event {
            PlayerEvent::Ready { duration } => {
                // The server first learns that I watch, then what I see; and
                // nothing is heard at a volume changed since the opening.
                let mut commands = self.with_viewer(|viewer| viewer.player_ready(now, duration));
                commands.splice(0..0, self.tell_watched(states));
                let volume = self.player_volume(states);
                let watch = self.playback.watch.as_mut();
                let open = watch.and_then(|watch| watch.player.as_mut());
                commands.splice(0..0, open.and_then(|open| open.set_volume(volume)));
                commands
            }
            PlayerEvent::Sample(sample) => {
                let commands = self.with_viewer(|viewer| viewer.sampled(now, &sample));
                self.forget_click_needed();
                commands
            }
            PlayerEvent::NeedsClick => {
                open.needs_click = true;
                Vec::new()
            }
            PlayerEvent::Failed(fault) => self.player_failed(fault),
        }
    }

    fn forget_click_needed(&mut self) {
        let watch = self.playback.watch.as_mut();
        if let Some(open) = watch.and_then(|watch| watch.player.as_mut())
            && open.viewer.following() != playback::Following::Starting
        {
            open.needs_click = false;
        }
    }

    /// F536: the component is freed, the choice stays for the next item.
    /// Refused by YouTube, I go on counting among those who watch: the server
    /// skips once all of them are refused. Broken here, I do not watch.
    fn player_failed(&mut self, fault: PlayerFault) -> Vec<Command> {
        let mut commands = Vec::new();
        if let Some(watch) = &mut self.playback.watch
            && let Some(open) = &watch.player
        {
            let entry = open.entry;
            watch.failed = Some((entry, fault));
            commands.extend(match fault {
                PlayerFault::Refused => watch.tell(Some(entry)),
                PlayerFault::Broken => watch.tell(None),
            });
        }
        commands.extend(self.with_viewer(|viewer| viewer.failed(fault)));
        commands.extend(self.close_player());
        commands
    }

    /// The server refused a request of the player (a gesture I no longer had
    /// the right to): back to what all see.
    pub(super) fn playback_refused(&mut self) -> Vec<Command> {
        let now = self.storage.clock.now();
        let watch = self.playback.watch.as_ref();
        let Some(heard) = watch.and_then(|watch| Some(watch.player.as_ref()?.heard)) else {
            return Vec::new();
        };
        self.with_viewer(|viewer| viewer.put_back(now, heard))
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
                let playing = states.state(server)?.playing(*channel).is_some();
                let channel_id = *channel;
                return (was_cut && playing)
                    .then(|| request(server, PlaybackRequest::FetchPlayback { channel_id }));
            }
        }
        None
    }
}

impl Watch {
    /// The item the server is to know I watch: what to send, if it changed.
    fn tell(&mut self, entry: Option<PlaybackEntryId>) -> Option<Command> {
        if self.told == entry {
            return None;
        }
        let (server, _) = self.place;
        let before = std::mem::replace(&mut self.told, entry);
        let message = match (entry, before) {
            // It also ends the one before.
            (Some(entry_id), _) => PlaybackRequest::WatchPlayback { entry_id },
            (None, Some(entry_id)) => PlaybackRequest::UnwatchPlayback { entry_id },
            (None, None) => return None,
        };
        Some(request(server, message))
    }
}

/// The video this channel plays; music needs no player.
fn video_of((server, channel): Place, states: &dyn ServerStates) -> Option<&PlayingNow> {
    let playing = states.state(server)?.playing(channel)?;
    (playing.entry.media == PlaybackMedia::Video).then_some(playing)
}
