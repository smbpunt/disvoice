//! Buttons and sliders of the banners and the queues (F523, F528): what I
//! ask for everyone. The server decides; nothing changes here before it says
//! so.

use std::time::Duration;

use disvoice_protocol::{
    MessageId, PlaybackAction, PlaybackEntryId, PlaybackMedia, PlaybackPosition, PlaybackRequest,
};

use super::super::super::command::Command;
use super::super::super::intent::{PlaybackOrder, SharedSlider, Step};
use super::super::super::playback::{self, ChannelFacts};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::commands::order;
use super::{Place, PlaybackModel, QueueOf, playing};
use crate::state::playback::PlayingNow;

/// A second press on "Next", "Remove" or "Watch together" within this time
/// is that of a double click: the item that has just come under the pointer
/// stays, and a video is launched once.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// One arrow on the progress bar.
const POSITION_STEP: Duration = Duration::from_secs(10);

/// A button with this guard, and the queue or the channel it is in or acts on:
/// "Next" on the music then on the video are two presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pressed {
    Next(QueueOf),
    Remove(QueueOf),
    /// A button of the whole queue (F562).
    Whole(QueueOf),
    /// "Watch together" under this message (F518).
    Together(Place, MessageId),
}

impl Pressed {
    /// Could a double click on `before` press this one? The buttons of the
    /// whole queue come and go: they take the place of "Next", and the rows
    /// move up when their question closes.
    fn follows(self, before: Self) -> bool {
        let same_queue = self.queue().is_some() && self.queue() == before.queue();
        let whole = [self, before]
            .iter()
            .any(|one| matches!(one, Self::Whole(_)));
        self == before || (same_queue && whole)
    }

    fn queue(self) -> Option<QueueOf> {
        match self {
            Self::Next(of) | Self::Remove(of) | Self::Whole(of) => Some(of),
            Self::Together(..) => None,
        }
    }
}

/// Slider that holds for everyone, held or just released: it is drawn there,
/// and not where the server says. The music and the video each have theirs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    value: f32,
    /// The item of a position.
    entry: Option<PlaybackEntryId>,
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Under the pointer.
    Held,
    /// Still under the pointer, but its item is over: what is left of the
    /// drag moves nothing, above all not the next item.
    Over,
    /// Released: until the server answered the request of this number.
    Sent(u64),
}

impl PlaybackModel {
    /// Where this slider is held.
    pub(crate) fn held_value(&self, slider: SharedSlider) -> Option<f32> {
        let held = self.held.get(&slider)?;
        (held.phase != Phase::Over).then_some(held.value)
    }

    /// Is the progress of a video under the pointer?
    pub(super) fn drags_the_video(&self) -> bool {
        self.held.iter().any(|(slider, held)| {
            let (_, media) = queue_of(*slider);
            media == PlaybackMedia::Video && !matches!(held.phase, Phase::Sent(_))
        })
    }
}

impl AppModel {
    pub(in super::super) fn playback_order(
        &mut self,
        place: Place,
        asked: PlaybackOrder,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let (entry_id, action) = match asked {
            PlaybackOrder::OpenQueue(media) => return self.open_queue((place, media), states),
            PlaybackOrder::CloseQueue => {
                self.close_queue();
                return Vec::new();
            }
            PlaybackOrder::Whole(media, asked) => {
                return self.queue_order((place, media), asked, states);
            }
            PlaybackOrder::Skip(media, entry)
                if self.first_press(Pressed::Next((place, media))) =>
            {
                (entry, PlaybackAction::Skip)
            }
            PlaybackOrder::Remove(media, entry)
                if self.first_press(Pressed::Remove((place, media))) =>
            {
                (entry, PlaybackAction::Remove)
            }
            PlaybackOrder::Skip(..) | PlaybackOrder::Remove(..) => return Vec::new(),
            PlaybackOrder::SetSpeed(entry, speed) => (entry, PlaybackAction::SetSpeed { speed }),
            PlaybackOrder::Pause(entry) => match self.place_in(place, entry, states) {
                Some(position_ms) => (entry, PlaybackAction::Pause { position_ms }),
                None => return Vec::new(),
            },
            PlaybackOrder::Resume(entry) => match self.place_in(place, entry, states) {
                Some(position_ms) => (entry, PlaybackAction::Resume { position_ms }),
                None => return Vec::new(),
            },
        };
        let request = PlaybackRequest::ControlPlayback { entry_id, action };
        vec![order(place.0, request, None)]
    }

    /// Position to send with an action on this item; `None` once it is over.
    fn place_in(
        &self,
        (server, channel): Place,
        entry: PlaybackEntryId,
        states: &dyn ServerStates,
    ) -> Option<PlaybackPosition> {
        let mut playing = states.state(server)?.all_playing(channel);
        let playing = playing.find(|playing| playing.entry.entry_id == entry)?;
        playback::sent(self.reached(playing))
    }

    /// Where everybody is in this item.
    fn reached(&self, playing: &PlayingNow) -> Duration {
        let now = self.storage.clock.now();
        playback::position(&playing.clock, playing.entry.duration_ms, now)
    }

    /// `false` for the second press of a double click.
    pub(super) fn first_press(&mut self, button: Pressed) -> bool {
        let now = self.storage.clock.now();
        let before = self
            .playback
            .pressed
            .filter(|(before, _)| button.follows(*before));
        if before.is_some_and(|(_, at)| now.saturating_duration_since(at) < DOUBLE_CLICK) {
            return false;
        }
        self.playback.pressed = Some((button, now));
        true
    }

    /// Click or drag: the slider follows the pointer, nothing is sent.
    pub(in super::super) fn hold_shared(
        &mut self,
        slider: SharedSlider,
        value: f32,
        states: &dyn ServerStates,
    ) {
        let held = self.playback.held.get(&slider);
        if held.is_some_and(|held| held.phase == Phase::Over) {
            return;
        }
        let held = Held {
            value,
            entry: entry_under(slider, states),
            phase: Phase::Held,
        };
        self.playback.held.insert(slider, held);
    }

    /// Released: the value goes to everyone, once.
    pub(in super::super) fn release_shared(
        &mut self,
        slider: SharedSlider,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(held) = self.playback.held.get(&slider).copied() else {
            return Vec::new();
        };
        let request = match held.phase {
            Phase::Sent(_) => return Vec::new(),
            Phase::Over => None,
            Phase::Held => {
                let playing = playing(queue_of(slider), states);
                playing.and_then(|now| position_in(now, held.value))
            }
        };
        self.playback.held.remove(&slider);
        let Some(request) = request else {
            return Vec::new();
        };
        let ticket = self.next_ticket();
        let phase = Phase::Sent(ticket);
        self.playback.held.insert(slider, Held { phase, ..held });
        vec![order(queue_of(slider).0.0, request, Some(ticket))]
    }

    /// Arrow on such a slider: sent at once. Several in a row add up: each
    /// starts from where the one before it goes.
    pub(in super::super) fn step_shared(
        &mut self,
        slider: SharedSlider,
        step: Step,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let playing = playing(queue_of(slider), states);
        let Some(value) = playing.and_then(|now| self.step_in(slider, now, step)) else {
            return Vec::new();
        };
        self.hold_shared(slider, value, states);
        self.release_shared(slider, states)
    }

    /// The position one step further, in percent of this item.
    fn step_in(&self, slider: SharedSlider, playing: &PlayingNow, step: Step) -> Option<f32> {
        let length = Duration::from_millis(playing.entry.duration_ms?.get());
        let on_its_way = self.playback.held_value(slider);
        let here = on_its_way.map_or_else(|| self.reached(playing), |value| part(length, value));
        let there = match step {
            Step::Down => here.saturating_sub(POSITION_STEP),
            Step::Up => here.saturating_add(POSITION_STEP).min(length),
        };
        Some(percent_of(length, there))
    }

    /// Where such a slider is drawn; `None` without anything to set.
    pub(crate) fn shared_value(
        &self,
        slider: SharedSlider,
        states: &dyn ServerStates,
    ) -> Option<f32> {
        if let Some(value) = self.playback.held_value(slider) {
            return Some(value);
        }
        let PlayingNow { entry, clock, .. } = playing(queue_of(slider), states)?;
        let now = self.storage.clock.now();
        let length = Duration::from_millis(entry.duration_ms?.get());
        let here = playback::drawn(clock, entry.duration_ms, now);
        Some(percent_of(length, here).min(100.0))
    }

    /// The server answered this request: the slider that sent it shows what is
    /// true.
    pub(super) fn forget_released(&mut self, ticket: u64) {
        let held = &mut self.playback.held;
        held.retain(|_, held| held.phase != Phase::Sent(ticket));
    }

    /// After each action or event: a position leaves an item that is over, and
    /// what can no longer be moved is let go; its release would never come.
    pub(super) fn settle_held(&mut self, states: &dyn ServerStates) {
        let held = std::mem::take(&mut self.playback.held).into_iter();
        let kept = held.filter_map(|(slider, held)| {
            let of = queue_of(slider);
            let ((server, channel), media) = of;
            let shown =
                self.drawn_here(states).contains(&of) || self.banner_apart(states) == Some(of);
            let state = states.state(server);
            let mine = state.is_some_and(|state| {
                let facts = ChannelFacts::of(state, channel);
                let controlled = facts.controlled(media);
                controlled.is_ok_and(|playing| !playing.is_stuck())
            });
            let same = entry_under(slider, states) == held.entry;
            let phase = match held.phase {
                _ if !(shown && mine) => return None,
                Phase::Held if !same => Phase::Over,
                Phase::Sent(_) if !same => return None,
                Phase::Held | Phase::Over | Phase::Sent(_) => held.phase,
            };
            Some((slider, Held { phase, ..held }))
        });
        self.playback.held = kept.collect();
    }
}

/// The item whose position this slider sets.
fn entry_under(slider: SharedSlider, states: &dyn ServerStates) -> Option<PlaybackEntryId> {
    playing(queue_of(slider), states).map(|playing| playing.entry.entry_id)
}

/// The music or the videos this slider acts on.
fn queue_of(slider: SharedSlider) -> QueueOf {
    match slider {
        SharedSlider::Position(server, channel, media) => ((server, channel), media),
    }
}

/// This percentage of an item.
fn part(length: Duration, percent: f32) -> Duration {
    length.mul_f64(f64::from(percent) / 100.0)
}

fn percent_of(length: Duration, here: Duration) -> f32 {
    here.as_secs_f32() / length.as_secs_f32().max(1.0) * 100.0
}

fn position_in(PlayingNow { entry, .. }: &PlayingNow, value: f32) -> Option<PlaybackRequest> {
    let length = Duration::from_millis(entry.duration_ms?.get());
    let position_ms = playback::sent(part(length, value))?;
    Some(PlaybackRequest::ControlPlayback {
        entry_id: entry.entry_id,
        action: PlaybackAction::Seek { position_ms },
    })
}
