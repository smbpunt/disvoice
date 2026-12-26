//! Buttons and sliders of the banner and the queue (F523, F526, F528): what I
//! ask for everyone. The server decides; nothing changes here before it says
//! so.

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, MessageId, PlaybackAction, PlaybackEntryId, PlaybackPosition, PlaybackRequest,
    PlaybackVolume,
};

use super::super::super::command::Command;
use super::super::super::intent::{PlaybackOrder, SharedSlider, Slider, Step};
use super::super::super::playback::{self, ChannelFacts};
use super::super::super::sliders;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::commands::order;
use super::{Place, PlaybackModel};
use crate::servers::ServerId;
use crate::state::playback::PlayingNow;

/// A second press on "Next", "Remove" or "Watch together" within this time
/// is that of a double click: the item that has just come under the pointer
/// stays, and a video is launched once.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// One arrow on the progress bar.
const POSITION_STEP: Duration = Duration::from_secs(10);

/// A button with this guard, and the channel it is in or acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pressed {
    Next(Place),
    Remove(Place),
    /// "Watch together" under this message (F518).
    Together(Place, MessageId),
}

/// Slider that holds for everyone, held or just released: it is drawn there,
/// and not where the server says.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    slider: SharedSlider,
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
        let held = self.held.filter(|held| held.slider == slider)?;
        (held.phase != Phase::Over).then_some(held.value)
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
            PlaybackOrder::OpenQueue => return self.open_queue(place, states),
            PlaybackOrder::CloseQueue => {
                self.close_queue();
                return Vec::new();
            }
            PlaybackOrder::Skip(entry) if self.first_press(Pressed::Next(place)) => {
                (entry, PlaybackAction::Skip)
            }
            PlaybackOrder::Remove(entry) if self.first_press(Pressed::Remove(place)) => {
                (entry, PlaybackAction::Remove)
            }
            PlaybackOrder::Skip(_) | PlaybackOrder::Remove(_) => return Vec::new(),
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
        place: Place,
        entry: PlaybackEntryId,
        states: &dyn ServerStates,
    ) -> Option<PlaybackPosition> {
        let playing = playing(place, states);
        let playing = playing.filter(|playing| playing.entry.entry_id == entry)?;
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
        let before = self.playback.pressed.filter(|(same, _)| *same == button);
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
        let held = self.playback.held.filter(|held| held.slider == slider);
        if held.is_some_and(|held| held.phase == Phase::Over) {
            return;
        }
        self.playback.held = Some(Held {
            slider,
            value,
            entry: entry_under(slider, states),
            phase: Phase::Held,
        });
    }

    /// Released: the value goes to everyone, once.
    pub(in super::super) fn release_shared(
        &mut self,
        slider: SharedSlider,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let held = self.playback.held.filter(|held| held.slider == slider);
        let Some(held) = held else {
            return Vec::new();
        };
        let request = match held.phase {
            Phase::Sent(_) => return Vec::new(),
            Phase::Over => None,
            Phase::Held => match slider {
                SharedSlider::Volume(_, channel) => common_volume(channel, held.value),
                SharedSlider::Position(server, channel) => {
                    playing((server, channel), states).and_then(|now| position_in(now, held.value))
                }
            },
        };
        self.playback.held = None;
        let Some(request) = request else {
            return Vec::new();
        };
        let ticket = self.next_ticket();
        self.playback.held = Some(Held {
            phase: Phase::Sent(ticket),
            ..held
        });
        vec![order(server_of(slider), request, Some(ticket))]
    }

    /// Arrow on such a slider: sent at once. Several in a row add up: each
    /// starts from where the one before it goes.
    pub(in super::super) fn step_shared(
        &mut self,
        slider: SharedSlider,
        step: Step,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let value = match slider {
            SharedSlider::Volume(..) => self
                .shared_value(slider, states)
                .map(|value| sliders::stepped(Slider::Shared(slider), value, step)),
            SharedSlider::Position(server, channel) => {
                playing((server, channel), states).and_then(|now| self.step_in(slider, now, step))
            }
        };
        let Some(value) = value else {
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
        match slider {
            SharedSlider::Volume(server, channel) => {
                let queue = states.state(server)?.playback_queue(channel)?;
                // At most 100.
                Some(queue.volume.get() as f32)
            }
            SharedSlider::Position(server, channel) => {
                let PlayingNow { entry, clock } = playing((server, channel), states)?;
                let now = self.storage.clock.now();
                let length = Duration::from_millis(entry.duration_ms?.get());
                let here = playback::drawn(clock, entry.duration_ms, now);
                Some(percent_of(length, here).min(100.0))
            }
        }
    }

    /// The server answered this request: the slider that sent it shows what is
    /// true.
    pub(super) fn forget_released(&mut self, ticket: u64) {
        let held = &mut self.playback.held;
        held.take_if(|held| held.phase == Phase::Sent(ticket));
    }

    /// After each action or event: a position leaves an item that is over, and
    /// what can no longer be moved is let go; its release would never come.
    pub(super) fn settle_held(&mut self, states: &dyn ServerStates) {
        let Some(held) = self.playback.held else {
            return;
        };
        let (SharedSlider::Volume(server, channel) | SharedSlider::Position(server, channel)) =
            held.slider;
        let place = (server, channel);
        let shown = self.banner_places(states).contains(&Some(place));
        let state = states.state(server);
        let mine = state.is_some_and(|state| ChannelFacts::of(state, channel).controlled().is_ok());
        let same = entry_under(held.slider, states) == held.entry;
        self.playback.held = match held.phase {
            _ if !(shown && mine) => None,
            Phase::Held if !same => Some(Held {
                phase: Phase::Over,
                ..held
            }),
            Phase::Sent(_) if !same => None,
            Phase::Held | Phase::Over | Phase::Sent(_) => Some(held),
        };
    }
}

fn playing((server, channel): Place, states: &dyn ServerStates) -> Option<&PlayingNow> {
    states.state(server)?.playing(channel)
}

/// The item whose position this slider sets.
fn entry_under(slider: SharedSlider, states: &dyn ServerStates) -> Option<PlaybackEntryId> {
    match slider {
        SharedSlider::Position(server, channel) => {
            playing((server, channel), states).map(|playing| playing.entry.entry_id)
        }
        SharedSlider::Volume(..) => None,
    }
}

fn server_of(slider: SharedSlider) -> ServerId {
    match slider {
        SharedSlider::Volume(server, _) | SharedSlider::Position(server, _) => server,
    }
}

/// This percentage of an item.
fn part(length: Duration, percent: f32) -> Duration {
    length.mul_f64(f64::from(percent) / 100.0)
}

fn percent_of(length: Duration, here: Duration) -> f32 {
    here.as_secs_f32() / length.as_secs_f32().max(1.0) * 100.0
}

fn common_volume(channel_id: ChannelId, value: f32) -> Option<PlaybackRequest> {
    // A percentage already bounded by the slider.
    let volume = PlaybackVolume::new(value.round() as u64).ok()?;
    Some(PlaybackRequest::SetPlaybackVolume { channel_id, volume })
}

fn position_in(PlayingNow { entry, .. }: &PlayingNow, value: f32) -> Option<PlaybackRequest> {
    let length = Duration::from_millis(entry.duration_ms?.get());
    let position_ms = playback::sent(part(length, value))?;
    Some(PlaybackRequest::ControlPlayback {
        entry_id: entry.entry_id,
        action: PlaybackAction::Seek { position_ms },
    })
}
