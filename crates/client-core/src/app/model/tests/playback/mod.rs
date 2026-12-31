//! The player of the videos, from the clicks to a fake web component (F530 to
//! F536), without a network and on a false clock.

mod answers;
mod banner;
mod bar;
mod both;
mod card;
mod card_place;
mod commands;
mod launched;
mod leaving;
mod lost;
mod offers;
mod opening;
mod queue;
pub(super) mod queue_orders;
mod row;
mod search;
mod see_video;
mod server;
mod share_sound;
mod sound;
mod together;
mod video_bar;
mod visibility;
mod watch;
mod which_one;
mod window_offers;
mod window_rule;
mod windows;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    ChannelPlayback, ClientMessage, CurrentPlayback, Nickname, PlaybackClock, PlaybackEntry,
    PlaybackEntryId, PlaybackEvent, PlaybackMedia, PlaybackPosition, PlaybackQueue,
    PlaybackRequest, PlaybackRequester, PlaybackSpeed, PlaybackState, PreviewTitle, ServerMessage,
    VideoId, VoiceJoinReason,
};

use super::alerts::voice_joined;
use super::share::{A, in_voice};
use super::storage::{TestClock, advance};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, PlaybackIntent};
use crate::app::interface_prefs::YoutubeAgreement;
use crate::app::video_plan::PlayerRoom;
use crate::app::view::PlayerStatus;
use crate::player::fake::{FakeCall, FakeHost};
use crate::player::{
    PlayerCommand, PlayerEvent, PlayerId, PlayerMute, PlayerOrder, PlayerSample, PlayerSeat,
    PlayerShown, PlayerSound, PlayerState, PlayerWindow, SeatEvents,
};
use crate::servers::{ServerEvent, ServerEventKind};

const LENGTH: Duration = Duration::from_secs(212);

/// The model, the seat of the interface with its fake component, and a page
/// that obeys at once.
struct Rig {
    harness: Harness,
    host: FakeHost,
    seat: PlayerSeat<FakeHost>,
    said: Rc<RefCell<Vec<(PlayerId, PlayerEvent)>>>,
    /// Requests of the player, in order.
    sent: Vec<PlaybackRequest>,
    /// Everything asked of the component.
    calls: Vec<FakeCall>,
    playing: bool,
    position: Duration,
    /// Sound of the page; `None`: it does not say it.
    sound: Option<PlayerSound>,
}

fn entry_id(id: u64) -> PlaybackEntryId {
    PlaybackEntryId::new(id).unwrap()
}

/// An item, music or video.
#[derive(Debug, Clone)]
struct Item {
    media: PlaybackMedia,
    entry: PlaybackEntry,
}

/// Item `id`, asked for by `requester`.
fn item(id: u64, media: PlaybackMedia, requester: u64) -> Item {
    let entry = PlaybackEntry {
        entry_id: entry_id(id),
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new("Un titre").unwrap(),
        requester: PlaybackRequester {
            user_id: user(requester),
            nickname: Nickname::new("bob").unwrap(),
        },
        duration_ms: None,
    };
    Item { media, entry }
}

/// `item` plays in the room.
fn current(item: Item, state: PlaybackState, seconds: u64) -> ChannelPlayback {
    current_in(SALON, item, state, seconds)
}

fn current_in(room: u64, item: Item, state: PlaybackState, seconds: u64) -> ChannelPlayback {
    ChannelPlayback {
        channel_id: channel(room),
        media: item.media,
        current: CurrentPlayback {
            entry: item.entry,
            clock: PlaybackClock {
                state,
                position_ms: PlaybackPosition::new(seconds * 1000).unwrap(),
                speed: PlaybackSpeed::Normal,
            },
            note: None,
            hold: None,
        },
    }
}

fn started(playback: ChannelPlayback) -> PlaybackEvent {
    PlaybackEvent::PlaybackChanged {
        channel_id: playback.channel_id,
        media: playback.media,
        current: Some(playback.current),
    }
}

/// No more `media` plays in `room`.
fn ended(room: u64, media: PlaybackMedia) -> PlaybackEvent {
    PlaybackEvent::PlaybackChanged {
        channel_id: channel(room),
        media,
        current: None,
    }
}

/// The queues of `room` hold these items, each in that of its kind.
fn queues(room: u64, items: &[Item]) -> Vec<PlaybackEvent> {
    let mut events = Vec::new();
    for media in PlaybackMedia::ALL {
        let of_kind = items.iter().filter(|item| item.media == media);
        let entries = of_kind.map(|item| item.entry.clone()).collect();
        let changes = PlaybackQueue::new(entries).unwrap().told_whole();
        events.extend(
            changes
                .into_iter()
                .map(|change| PlaybackEvent::PlaybackQueueChanged {
                    channel_id: channel(room),
                    media,
                    change,
                }),
        );
    }
    events
}

impl Rig {
    /// In the room with bob, its call view laid with room for a player;
    /// nothing plays.
    fn new(role: Role) -> Self {
        let mut harness = in_voice(role);
        harness.model.storage.clock = Arc::new(TestClock::stopped());
        harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
        let (host, said) = (FakeHost::default(), Rc::default());
        let sink: Rc<RefCell<Vec<_>>> = Rc::clone(&said);
        let events: SeatEvents = Rc::new(move |id, event| sink.borrow_mut().push((id, event)));
        let mut rig = Self {
            harness,
            seat: PlayerSeat::new(host.clone(), events),
            host,
            said,
            sent: Vec::new(),
            calls: Vec::new(),
            playing: false,
            position: Duration::ZERO,
            sound: None,
        };
        rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));
        rig
    }

    /// Bob's video 7 plays for all, at 60 s; the agreement is given, and
    /// "Watch" clicked.
    fn watching(role: Role) -> Self {
        let mut rig = Self::new(role);
        rig.harness.model.interface.youtube = YoutubeAgreement::Given;
        rig.play(7);
        rig.act(PlaybackIntent::Watch);
        rig.ready();
        rig.run(8);
        assert_eq!(rig.status(), Some(PlayerStatus::Playing));
        rig.sent.clear();
        rig.calls.clear();
        rig
    }

    /// Bob's video `id` plays for all, at 60 s.
    fn play(&mut self, id: u64) {
        let video = item(id, PlaybackMedia::Video, BOB);
        self.changed(Some(current(video, PlaybackState::Playing, 60)));
    }

    /// The music, or the video, that plays now in the room; `None`: nothing
    /// plays any more, of either.
    fn changed(&mut self, current: Option<ChannelPlayback>) {
        if let Some(playback) = current {
            return self.told(started(playback));
        }
        let state = self.harness.states.servers.get(&A).unwrap();
        let playing = state.all_playing(channel(SALON));
        let over: Vec<_> = playing.map(|playing| playing.media).collect();
        for media in over {
            self.told(ended(SALON, media));
        }
    }

    /// Bob's music `id` in the room.
    fn music(&mut self, id: u64, state: PlaybackState) {
        let music = item(id, PlaybackMedia::Music, BOB);
        self.changed(Some(current(music, state, 30)));
    }

    fn told(&mut self, event: PlaybackEvent) {
        self.message(ServerMessage::Playback(event));
    }

    /// A message of the server, at the time of the false clock.
    fn message(&mut self, message: ServerMessage) {
        let now = self.harness.model.storage.clock.now();
        if let Some(state) = self.harness.states.servers.get_mut(&A) {
            state.apply_at(&message, now);
        }
        self.event(ServerEventKind::Message(Box::new(message)));
    }

    /// An event whose state is already applied.
    fn event(&mut self, kind: ServerEventKind) {
        let event = ServerEvent { server: A, kind };
        let model = &mut self.harness.model;
        let commands = model.handle_event(&event, &self.harness.states);
        self.carry_out(commands);
    }

    fn act(&mut self, action: PlaybackIntent) {
        self.intent(Intent::Playback(action));
    }

    fn intent(&mut self, intent: Intent) {
        let commands = self.harness.intent(intent);
        self.carry_out(commands);
    }

    /// After what a test changed by itself in the model.
    fn settle(&mut self) {
        let commands = self.harness.model.follow_playback(&self.harness.states);
        self.carry_out(commands);
    }

    /// As the interface and the engine do.
    fn carry_out(&mut self, commands: Vec<Command>) {
        for command in commands {
            match command {
                Command::Player(command) => self.apply(command),
                Command::Request {
                    message: ClientMessage::Playback(request),
                    ..
                } => self.sent.push(request),
                _ => {}
            }
        }
        let said: Vec<_> = self.said.take();
        for (id, event) in said {
            self.act(PlaybackIntent::Player(id, event));
        }
    }

    fn apply(&mut self, command: PlayerCommand) {
        if let PlayerCommand::Open(_, _, setup) = &command {
            (self.playing, self.position) = (false, Duration::ZERO);
            self.sound = Some(setup.sound);
        }
        self.seat.apply(command, Some(&()));
        for call in self.host.take_calls() {
            match call {
                FakeCall::Ordered(PlayerOrder::Play) => self.playing = true,
                FakeCall::Ordered(PlayerOrder::Pause) => self.playing = false,
                FakeCall::Ordered(PlayerOrder::Seek(to)) => self.position = to,
                FakeCall::Ordered(PlayerOrder::Sample) => {
                    self.host.say(PlayerEvent::Sample(self.sample()));
                    continue;
                }
                FakeCall::Ordered(PlayerOrder::Mute) => self.mutes(PlayerMute::On),
                FakeCall::Ordered(PlayerOrder::Unmute) => self.mutes(PlayerMute::Off),
                FakeCall::Ordered(PlayerOrder::SetSpeed(_))
                | FakeCall::Placed(_)
                | FakeCall::Shown(_) => {}
            }
            self.calls.push(call);
        }
    }

    fn mutes(&mut self, mute: PlayerMute) {
        if let Some(sound) = &mut self.sound {
            sound.mute = mute;
        }
    }

    fn sample(&self) -> PlayerSample {
        PlayerSample {
            position: self.position,
            duration: Some(LENGTH),
            state: if self.playing {
                PlayerState::Playing
            } else {
                PlayerState::Paused
            },
            speed: 100,
            sound: self.sound,
        }
    }

    fn page_says(&mut self, event: PlayerEvent) {
        self.host.say(event);
        self.carry_out(Vec::new());
    }

    fn ready(&mut self) {
        let duration = Some(LENGTH);
        self.page_says(PlayerEvent::Ready { duration });
    }

    /// Time goes by: the engine wakes only when the model asks for it.
    fn run(&mut self, seconds: u64) {
        let step = Duration::from_millis(250);
        for _ in 0..seconds * 4 {
            advance(&mut self.harness, step);
            if self.playing {
                self.position += step;
            }
            if self.harness.model.playback_due_in() == Some(Duration::ZERO) {
                let commands = self.harness.model.playback_tick(&self.harness.states);
                self.carry_out(commands);
            }
        }
    }

    fn status(&self) -> Option<PlayerStatus> {
        self.harness.view().player
    }

    /// Is the component on screen, and playing?
    fn seen(&self) -> (bool, bool) {
        let shows = self.calls.iter().rev().find_map(|call| match call {
            FakeCall::Shown(shown) => Some(*shown == PlayerShown::Shown),
            FakeCall::Ordered(_) | FakeCall::Placed(_) => None,
        });
        (shows.unwrap_or(true), self.playing)
    }
}
