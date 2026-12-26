//! Orders given to the player and not seen done: their effect is ours, never
//! a gesture.

use std::time::{Duration, Instant};

use disvoice_protocol::PlaybackSpeed;

use super::motion::Step;
use crate::player::{PlayerOrder, PlayerSample, PlayerState};

/// Time an order has to be seen done; beyond, it is lost.
const DONE_IN: Duration = Duration::from_secs(4);

/// Same, while the player loads.
const LOADED_IN: Duration = Duration::from_secs(60);

/// A pause the player does not take is given again after this time.
const PAUSE_AGAIN: Duration = Duration::from_secs(1);

/// Same, for a "play". Never lost: until it is seen done, a player that stays
/// paused was not paused by the person.
const PLAY_AGAIN: Duration = Duration::from_secs(4);

/// An order; positions in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Order {
    Play,
    Pause,
    Seek(f64),
    Speed(PlaybackSpeed),
}

impl Order {
    pub(super) fn to_player(self) -> PlayerOrder {
        match self {
            Self::Play => PlayerOrder::Play,
            Self::Pause => PlayerOrder::Pause,
            Self::Seek(to) => {
                PlayerOrder::Seek(Duration::try_from_secs_f64(to).unwrap_or_default())
            }
            Self::Speed(speed) => PlayerOrder::SetSpeed(speed),
        }
    }

    /// Does `self` make `before` pointless?
    fn replaces(self, before: Self) -> bool {
        match (self, before) {
            (Self::Play | Self::Pause, Self::Play | Self::Pause)
            | (Self::Seek(_), Self::Seek(_))
            | (Self::Speed(_), Self::Speed(_)) => true,
            (Self::Play | Self::Pause | Self::Seek(_) | Self::Speed(_), _) => false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Given {
    order: Order,
    at: Instant,
}

/// What a sample says of the orders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Settled {
    /// None was waiting: what the player shows comes from a person, or from
    /// YouTube.
    pub(super) quiet: bool,
    /// Our jump is done; when it was asked.
    pub(super) jumped: Option<Instant>,
}

/// The orders waiting to be seen done.
#[derive(Debug, Clone, Default)]
pub(super) struct Orders {
    given: Vec<Given>,
    /// Our jump has arrived and loads: the position stays right there.
    landed: bool,
}

impl Orders {
    pub(super) fn give(&mut self, order: Order, now: Instant) {
        self.given.retain(|before| !order.replaces(before.order));
        self.given.push(Given { order, at: now });
        if let Order::Seek(_) = order {
            self.landed = false;
        }
    }

    pub(super) fn waiting(&self) -> bool {
        !self.given.is_empty()
    }

    pub(super) fn playing(&self) -> bool {
        self.given.iter().any(|given| given.order == Order::Play)
    }

    pub(super) fn pausing(&self) -> bool {
        self.pause().is_some()
    }

    pub(super) fn seeking(&self) -> bool {
        self.seek().is_some()
    }

    /// Is a pause to be given again, the player still playing? A jump asked
    /// of a player that never started makes it start.
    pub(super) fn pause_ignored(&self, now: Instant) -> bool {
        let elapsed = |at: Instant| now.saturating_duration_since(at);
        self.pause().is_some_and(|at| elapsed(at) >= PAUSE_AGAIN)
    }

    /// Same for a "play".
    pub(super) fn play_ignored(&self, now: Instant) -> bool {
        let elapsed = |at: Instant| now.saturating_duration_since(at);
        self.given_at(Order::Play)
            .is_some_and(|at| elapsed(at) >= PLAY_AGAIN)
    }

    fn pause(&self) -> Option<Instant> {
        self.given_at(Order::Pause)
    }

    fn given_at(&self, order: Order) -> Option<Instant> {
        let given = self.given.iter().find(|given| given.order == order);
        given.map(|given| given.at)
    }

    fn seek(&self) -> Option<f64> {
        self.given.iter().find_map(|given| match given.order {
            Order::Seek(to) => Some(to),
            Order::Play | Order::Pause | Order::Speed(_) => None,
        })
    }

    /// Takes off what this sample shows done, or lost.
    pub(super) fn settle(&mut self, now: Instant, sample: &PlayerSample, step: &Step) -> Settled {
        let position = sample.position.as_secs_f64();
        if let Some(to) = self.seek() {
            if (position - to).abs() < 0.1 {
                self.landed = true;
            } else if self.landed && step.jumped() {
                // Arrived, then elsewhere: somebody jumped while it loaded.
                self.given.clear();
            }
        }
        let quiet = self.given.is_empty();
        let seeking = self.seeking();
        let mut jumped = None;
        self.given.retain(|given| {
            let done = is_done(given, now, sample, step, seeking);
            if done && matches!(given.order, Order::Seek(_)) {
                jumped = Some(given.at);
            }
            let loads = matches!(sample.state, PlayerState::Loading | PlayerState::Unstarted);
            let patience = if loads { LOADED_IN } else { DONE_IN };
            let lost =
                given.order != Order::Play && now.saturating_duration_since(given.at) > patience;
            !(done || lost)
        });
        Settled { quiet, jumped }
    }
}

fn is_done(given: &Given, now: Instant, sample: &PlayerSample, step: &Step, seeking: bool) -> bool {
    match given.order {
        Order::Play => step.pace,
        Order::Pause => match sample.state {
            PlayerState::Paused | PlayerState::Ended => true,
            PlayerState::Cued => !seeking,
            PlayerState::Unstarted | PlayerState::Playing | PlayerState::Loading => false,
        },
        Order::Seek(to) => {
            let played = now.saturating_duration_since(given.at).as_secs_f64() * step.speed;
            let there = (sample.position.as_secs_f64() - to).abs() < 2.0 + played;
            there && (step.pace || sample.state == PlayerState::Paused)
        }
        Order::Speed(speed) => sample.speed == speed.percent(),
    }
}
