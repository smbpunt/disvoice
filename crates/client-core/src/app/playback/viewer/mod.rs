//! A player kept with the others (F534), pure logic: the shared clock and
//! what the page says come in, the time with them; orders to the player,
//! requests and reports to the server come out. The rules and their figures
//! come from the measures of T202 (`docs/v1.14/decisions.md`).
//!
//! - [`orders`]: what the player was asked and has not been seen to do. In
//!   the meantime, nothing it shows is taken for a gesture.
//! - [`motion`]: whether the position advances, jumps or stays.
//! - [`sample`]: what each sample brings: advertisements, reports, catching
//!   up.
//! - [`gesture`]: what a person does in the player, and what it is worth.

mod gesture;
mod motion;
mod orders;
mod sample;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    PlaybackAction, PlaybackDuration, PlaybackReport, PlaybackSpeed, PlaybackState,
};

use super::control::Control;
use super::position::position;
use crate::player::{PlayerOrder, PlayerShown, PlayerState};
use crate::state::playback::HeardClock;
use gesture::Odd;
use motion::Motion;
use orders::{Order, Orders};
use sample::{CatchUp, Length};

/// Gap from which the player is put back with the others: with more, two
/// clients could be 1.5 s apart.
const GAP: f64 = 0.5;

/// Time a jump takes before the pictures move again, until it is learnt.
const FIRST_LEAD: f64 = 0.5;

/// Rest after a jump: a second one meanwhile would only add its own loading.
const REST: Duration = Duration::from_secs(5);

/// What must be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Out {
    /// By the player.
    Player(PlayerOrder),
    /// By the server, for everyone.
    Control(PlaybackAction),
    /// Told to the server.
    Report(PlaybackReport),
}

/// Where this player is, compared with the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Following {
    /// It has not really played yet.
    Starting,
    /// With them, or on its way.
    Together,
    /// Paused by the person, who does not control: "Join again".
    Alone,
    /// Three jumps did not bring it back: "Synchronize again".
    Behind,
}

/// The rules of one player, for one item.
#[derive(Debug, Clone)]
pub(crate) struct Viewer {
    clock: HeardClock,
    duration: Option<PlaybackDuration>,
    control: Control,
    ready: bool,
    shown: PlayerShown,
    /// Paused by the person, for them alone.
    alone: bool,
    /// The video has really played: before that, all is loading.
    begun: bool,
    motion: Motion,
    orders: Orders,
    odd: Odd,
    length: Length,
    catching: CatchUp,
}

impl Viewer {
    /// A player just opened; `lead` is what the one before learnt.
    pub(crate) fn new(
        clock: HeardClock,
        duration: Option<PlaybackDuration>,
        control: Control,
        lead: Option<f64>,
    ) -> Self {
        Self {
            clock,
            duration,
            control,
            ready: false,
            shown: PlayerShown::Shown,
            alone: false,
            begun: false,
            motion: Motion::default(),
            orders: Orders::default(),
            odd: Odd::default(),
            length: Length::default(),
            catching: CatchUp::new(lead.unwrap_or(FIRST_LEAD)),
        }
    }

    /// Paused by the person for them alone, before this player was opened: it
    /// waits for "Join again" too.
    pub(crate) fn stay_alone(&mut self) {
        self.alone = true;
    }

    /// Seconds a jump takes here, for the next player.
    pub(crate) fn lead(&self) -> f64 {
        self.catching.lead
    }

    /// The page takes orders.
    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }

    /// For the screen.
    pub(crate) fn following(&self) -> Following {
        if self.alone {
            Following::Alone
        } else if self.catching.gave_up() {
            Following::Behind
        } else if self.begun {
            Following::Together
        } else {
            Following::Starting
        }
    }

    /// Who controls may change at any moment (F522).
    pub(crate) fn set_control(&mut self, control: Control) {
        self.control = control;
    }

    /// The player takes orders. A latecomer opens where the others are.
    pub(crate) fn player_ready(&mut self, now: Instant, length: Option<Duration>) -> Vec<Out> {
        self.ready = true;
        self.length.cued(length, now);
        let mut out = Vec::new();
        if self.target(now) > 1.0 {
            self.jump(now, FIRST_LEAD, &mut out);
        }
        if self.clock.clock.speed != PlaybackSpeed::Normal {
            self.order(now, Order::Speed(self.clock.clock.speed), &mut out);
        }
        self.follow(now, &mut out);
        out
    }

    /// The server says where everybody is, and the length it knows.
    pub(crate) fn clock_heard(
        &mut self,
        now: Instant,
        clock: HeardClock,
        duration: Option<PlaybackDuration>,
    ) -> Vec<Out> {
        let before = (self.target(now), self.clock.clock);
        self.clock = clock;
        self.duration = duration;
        let mut out = Vec::new();
        // It waits for a first player: ours says again that it plays.
        if matches!(
            clock.clock.state,
            PlaybackState::Waiting | PlaybackState::Loading
        ) {
            self.length.tell_again();
        }
        if !self.ready {
            return out;
        }
        let target = self.target(now);
        let (was, is) = (before.1, self.clock.clock);
        let moved = (target - before.0).abs() > GAP
            || (was.state == PlaybackState::Playing) != (is.state == PlaybackState::Playing);
        let away = self
            .motion
            .position()
            .is_some_and(|there| (there - target).abs() > GAP);
        if moved && away && self.begun && !self.alone {
            self.jump(now, 0.0, &mut out);
        }
        if is.speed != was.speed && Some(is.speed.percent()) != self.motion.speed() {
            self.order(now, Order::Speed(is.speed), &mut out);
        }
        self.follow(now, &mut out);
        out
    }

    /// Taken off the screen, or back (F533): the pause is ours, and on its
    /// return the player goes where the others are.
    pub(crate) fn set_shown(&mut self, now: Instant, shown: PlayerShown) -> Vec<Out> {
        let mut out = Vec::new();
        if self.shown == shown {
            return out;
        }
        self.shown = shown;
        self.odd = Odd::default();
        if self.ready {
            if shown == PlayerShown::Shown && !self.alone {
                self.jump(now, 0.0, &mut out);
            }
            self.follow(now, &mut out);
        }
        out
    }

    /// "Join again": back with the others.
    pub(crate) fn rejoin(&mut self, now: Instant) -> Vec<Out> {
        self.alone = false;
        self.resynchronize(now)
    }

    /// "Synchronize again", once the player gave up.
    pub(crate) fn resynchronize(&mut self, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        if self.ready {
            self.catching.start_over();
            self.jump(now, 0.0, &mut out);
            self.follow(now, &mut out);
        }
        out
    }

    /// A request was refused: what was applied here without waiting is undone.
    pub(crate) fn put_back(&mut self, now: Instant, clock: HeardClock) -> Vec<Out> {
        self.clock_heard(now, clock, self.duration)
    }

    /// Is the page to be asked where it is? Off the screen, only until its
    /// pause is seen.
    pub(crate) fn wants_samples(&self) -> bool {
        let paused = self.motion.state() == Some(PlayerState::Paused);
        self.ready && (self.shown == PlayerShown::Shown || !paused)
    }

    /// On screen, playing or loading to, an advertisement included.
    pub(crate) fn plays(&self) -> bool {
        let state = self.motion.state();
        let runs = matches!(state, Some(PlayerState::Playing | PlayerState::Loading));
        self.shown == PlayerShown::Shown && (runs || self.length.is_of_another())
    }

    /// Something else than the video is on: an advertisement, supposedly.
    pub(crate) fn shows_another(&self) -> bool {
        self.length.is_of_another()
    }

    /// Where the others are, in seconds.
    fn target(&self, now: Instant) -> f64 {
        position(&self.clock, self.duration, now).as_secs_f64()
    }

    fn all_play(&self) -> bool {
        self.clock.clock.state == PlaybackState::Playing
    }

    /// Goes where the others are, further by the time a jump takes here, and
    /// by `more` for a player that has loaded nothing yet.
    fn jump(&mut self, now: Instant, more: f64, out: &mut Vec<Out>) {
        let speed = f64::from(self.clock.clock.speed.percent()) / 100.0;
        let lead = if self.all_play() {
            (self.catching.lead + more) * speed
        } else {
            0.0
        };
        let to = self.target(now) + lead;
        self.catching.rest(now + REST);
        self.length.sought(to, now);
        self.order(now, Order::Seek(to), out);
    }

    /// Plays or pauses as the clock says; plays too while the server waits
    /// for a first player to have begun.
    fn follow(&mut self, now: Instant, out: &mut Vec<Out>) {
        let state = self.motion.state().unwrap_or(PlayerState::Cued);
        let run = match self.clock.clock.state {
            PlaybackState::Playing | PlaybackState::Loading | PlaybackState::Waiting => {
                self.shown == PlayerShown::Shown && !self.alone
            }
            PlaybackState::Paused | PlaybackState::Unknown => false,
        };
        // Playing again what is over would start it from zero.
        let over = state == PlayerState::Ended && !self.orders.seeking();
        let runs = matches!(state, PlayerState::Playing | PlayerState::Loading);
        if run && !over && (!runs || self.orders.pausing()) {
            self.order(now, Order::Play, out);
        }
        if !run && (state != PlayerState::Paused || self.orders.playing()) {
            self.order(now, Order::Pause, out);
        }
    }

    fn order(&mut self, now: Instant, order: Order, out: &mut Vec<Out>) {
        self.odd = Odd::default();
        self.orders.give(order, now);
        out.push(Out::Player(order.to_player()));
    }
}
