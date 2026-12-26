//! What a person does in the player itself (F534), told apart from what the
//! client asked, from a loading and from an advertisement. By someone who
//! controls, it holds for everyone; by another, a pause holds for them alone,
//! and the rest is put back.

use std::time::{Duration, Instant};

use disvoice_protocol::{PlaybackAction, PlaybackClock, PlaybackSpeed, PlaybackState};

use super::super::control::Control;
use super::super::position::sent;
use super::motion::Step;
use super::orders::Order;
use super::{Out, Viewer};
use crate::player::{PlayerSample, PlayerState};
use crate::state::playback::HeardClock;

/// A pause, or what follows a jump, must last this long.
const LASTS: Duration = Duration::from_millis(450);

/// The position advances for this long before a video paused for all is
/// taken as resumed.
const RESUMED: f64 = 0.2;

/// A stop this close to the end is the end.
const END: f64 = 1.0;

/// The server answers a gesture within this time: no catching up before.
const ANSWERED_IN: Duration = Duration::from_millis(1500);

/// What nobody ordered, and is not sure yet.
#[derive(Debug, Clone, Default)]
pub(super) struct Odd {
    pause: Option<Instant>,
    /// When, and where to.
    jump: Option<(Instant, f64)>,
}

impl Odd {
    pub(super) fn jumping(&self) -> bool {
        self.jump.is_some()
    }
}

/// A gesture, once sure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gesture {
    Pause,
    Resume,
    Jump,
    /// `None`: a speed that is not offered (F523).
    Speed(Option<PlaybackSpeed>),
}

impl Viewer {
    /// None of our orders is waiting: is what this sample shows a gesture?
    pub(super) fn person(
        &mut self,
        now: Instant,
        sample: &PlayerSample,
        step: &Step,
        out: &mut Vec<Out>,
    ) {
        if self.paused_by_hand(now, sample) {
            self.gesture(now, sample.position, Gesture::Pause, out);
        }
        let stopped = self.clock.clock.state == PlaybackState::Paused || self.alone;
        if stopped && step.pace && self.motion.moving_for(now) > RESUMED {
            self.gesture(now, sample.position, Gesture::Resume, out);
        }
        if self.jumped_by_hand(now, sample, step) {
            self.gesture(now, sample.position, Gesture::Jump, out);
        }
        if sample.speed != self.clock.clock.speed.percent() {
            let mut offered = PlaybackSpeed::ALL.into_iter();
            let speed = offered.find(|speed| speed.percent() == sample.speed);
            self.gesture(now, sample.position, Gesture::Speed(speed), out);
        }
    }

    /// It lasts, everybody plays, and it is not the end of the video.
    fn paused_by_hand(&mut self, now: Instant, sample: &PlayerSample) -> bool {
        let ends = |length: Duration| length.saturating_sub(sample.position).as_secs_f64() <= END;
        let paused = sample.state == PlayerState::Paused
            && self.all_play()
            && !self.alone
            && !sample.duration.is_some_and(ends);
        if !paused {
            self.odd.pause = None;
            return false;
        }
        let since = *self.odd.pause.get_or_insert(now);
        now.saturating_duration_since(since) >= LASTS
    }

    /// Seen, then going on from there: a jump the player did not keep, or an
    /// advertisement in the way, is not one.
    fn jumped_by_hand(&mut self, now: Instant, sample: &PlayerSample, step: &Step) -> bool {
        let position = sample.position.as_secs_f64();
        if step.jumped() && sample.state != PlayerState::Ended {
            self.odd.jump = Some((now, position));
            return false;
        }
        let goes_on = self.motion.moving_for(now) > RESUMED || sample.state == PlayerState::Paused;
        let sure =
            |(at, _): &mut (Instant, f64)| goes_on && now.saturating_duration_since(*at) >= LASTS;
        let kept = self.odd.jump.take_if(sure);
        kept.is_some_and(|(_, to)| (position - to).abs() < 3.0)
    }

    fn gesture(&mut self, now: Instant, at: Duration, gesture: Gesture, out: &mut Vec<Out>) {
        self.odd = Odd::default();
        if self.alone {
            self.gesture_apart(now, gesture, out);
            return;
        }
        match (self.control, gesture) {
            (Control::Mine, Gesture::Speed(None)) | (Control::Others, Gesture::Speed(_)) => {
                self.order(now, Order::Speed(self.clock.clock.speed), out);
            }
            (Control::Mine, _) => self.ask_for_all(now, at, gesture, out),
            (Control::Others, Gesture::Pause) => self.alone = true,
            (Control::Others, Gesture::Resume) => self.order(now, Order::Pause, out),
            (Control::Others, Gesture::Jump) => self.jump(now, 0.0, out),
        }
    }

    /// Paused for this person alone: playing again joins the others, and a
    /// place chosen meanwhile is nobody's business.
    fn gesture_apart(&mut self, now: Instant, gesture: Gesture, out: &mut Vec<Out>) {
        match gesture {
            Gesture::Resume => out.extend(self.rejoin(now)),
            Gesture::Speed(_) => self.order(now, Order::Speed(self.clock.clock.speed), out),
            Gesture::Pause | Gesture::Jump => {}
        }
    }

    /// Sent as a button would, and applied here without waiting: the server
    /// answers with the clock of all.
    fn ask_for_all(&mut self, now: Instant, at: Duration, gesture: Gesture, out: &mut Vec<Out>) {
        let Some(position_ms) = sent(at) else {
            return;
        };
        let known = self.clock.clock;
        let (action, state, speed) = match gesture {
            Gesture::Pause => (
                PlaybackAction::Pause { position_ms },
                PlaybackState::Paused,
                known.speed,
            ),
            Gesture::Resume => (
                PlaybackAction::Resume { position_ms },
                PlaybackState::Playing,
                known.speed,
            ),
            Gesture::Jump => (
                PlaybackAction::Seek { position_ms },
                known.state,
                known.speed,
            ),
            Gesture::Speed(speed) => {
                let speed = speed.unwrap_or(known.speed);
                (PlaybackAction::SetSpeed { speed }, known.state, speed)
            }
        };
        self.clock = HeardClock {
            clock: PlaybackClock {
                state,
                position_ms,
                speed,
            },
            heard_at: now,
        };
        self.catching.rest(now + ANSWERED_IN);
        out.push(Out::Control(action));
    }
}
