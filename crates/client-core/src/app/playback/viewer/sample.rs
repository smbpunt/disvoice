//! What each sample brings (F534, F536): an advertisement set aside, "it
//! plays" and "it is a live" told to the server, the player brought back with
//! the others.

use std::time::{Duration, Instant};

use disvoice_protocol::{MAX_PLAYBACK_MS, PlaybackDuration, PlaybackReport};

use super::super::position::sent;
use super::orders::Order;
use super::{GAP, Out, Viewer};
use crate::player::{PlayerFault, PlayerSample, PlayerShown, PlayerState};

/// The position advances for this long before "it plays" is told.
const PLAYS_AFTER: f64 = 1.0;

/// A length that changes by this much is told again.
const LENGTH_CHANGED: f64 = 0.5;

/// By this much, it is that of something else: an advertisement, supposedly.
const LENGTH_OF_ANOTHER: f64 = 1.5;

/// No advertisement lasts this long: the first length was wrong.
const ADVERT_AT_MOST: Duration = Duration::from_secs(180);

/// A live starts further than any place asked for.
const LIVE_AHEAD: f64 = 30.0;

/// Further than the time gone by, by this much: a jump.
const JUMPED: f64 = 0.9;

/// Jumps tried in a row.
const TRIES: u8 = 3;

/// Without a gap for this long after the rest, the tries start over.
const CALM: Duration = Duration::from_secs(5);

/// A jump longer than this says nothing of the next one.
const QUICK_JUMP: Duration = Duration::from_secs(2);

/// Greatest advance taken, in seconds.
const LEAD_AT_MOST: f64 = 1.5;

/// Length of the video, and what betrays another content.
#[derive(Debug, Clone, Default)]
pub(super) struct Length {
    /// In seconds; the one known when the player was ready is trusted.
    known: Option<f64>,
    trusted: bool,
    /// Since when another one is seen.
    other: Option<Instant>,
    /// Last one told to the server.
    told: Option<f64>,
    /// Last place asked for, and when.
    asked: Option<(f64, Instant)>,
    /// Last position seen, when, and the length then.
    seen: Option<(f64, Instant, f64)>,
    live: bool,
}

impl Length {
    pub(super) fn cued(&mut self, length: Option<Duration>, now: Instant) {
        self.known = length.map(|length| length.as_secs_f64());
        self.trusted = length.is_some();
        self.asked = Some((0.0, now));
    }

    pub(super) fn sought(&mut self, to: f64, now: Instant) {
        self.asked = Some((to, now));
    }

    /// Something else than the video was shown last: an advertisement.
    pub(super) fn is_of_another(&self) -> bool {
        self.other.is_some()
    }

    /// "It plays" is to be told again: the server waits for it.
    pub(super) fn tell_again(&mut self) {
        self.told = None;
    }

    /// Is something else than the video shown?
    fn of_another(&mut self, now: Instant, length: Option<Duration>) -> bool {
        let Some(length) = length.map(|length| length.as_secs_f64()) else {
            return false;
        };
        let differs = |known: f64| (known - length).abs() > LENGTH_OF_ANOTHER;
        if self.trusted && self.known.is_some_and(differs) {
            let since = *self.other.get_or_insert(now);
            if now.saturating_duration_since(since) < ADVERT_AT_MOST {
                return true;
            }
        }
        self.other = None;
        self.known = Some(length);
        false
    }

    /// A person jumps in the player: that is a place asked for too. The video
    /// has `begun` then, and its length stays the same, while a live goes to
    /// its place before it begins.
    fn follow_jumps(&mut self, now: Instant, sample: &PlayerSample, begun: bool) {
        let position = sample.position.as_secs_f64();
        let length = sample.duration.map(|length| length.as_secs_f64());
        let before = self.seen.take();
        self.seen = length.map(|length| (position, now, length));
        if let Some(((from, at, was), length)) = before.zip(length) {
            let speed = f64::from(sample.speed) / 100.0;
            let played = now.saturating_duration_since(at).as_secs_f64() * speed;
            let same = (length - was).abs() <= LENGTH_OF_ANOTHER + played;
            if begun && same && position > from + played + JUMPED {
                self.sought(position, now);
            }
        }
    }

    /// F520, F536: no length once ready, then a position nobody asked for, or
    /// past the length. With the length the server knows (`told_by_all`), a
    /// place alone says nothing: a person may jump before ours has begun.
    fn looks_live(&self, now: Instant, sample: &PlayerSample, told_by_all: Option<f64>) -> bool {
        let Some((asked, at)) = self.asked.filter(|_| !self.trusted) else {
            return false;
        };
        let speed = f64::from(sample.speed) / 100.0;
        let played = now.saturating_duration_since(at).as_secs_f64() * speed;
        let position = sample.position.as_secs_f64();
        let end = sample.duration.unwrap_or_default().as_secs_f64();
        let known = told_by_all.is_some_and(|told| (told - end).abs() <= LENGTH_OF_ANOTHER);
        let ahead = !known && position > asked + played + LIVE_AHEAD;
        sample.state == PlayerState::Playing && (ahead || position > end + 2.0)
    }
}

/// Bringing the player back with the others.
#[derive(Debug, Clone)]
pub(super) struct CatchUp {
    /// Seconds a jump takes here, learnt.
    pub(super) lead: f64,
    rest_until: Option<Instant>,
    /// Samples in a row with a gap.
    off: u8,
    tries: u8,
}

impl CatchUp {
    pub(super) fn new(lead: f64) -> Self {
        Self {
            lead,
            rest_until: None,
            off: 0,
            tries: 0,
        }
    }

    pub(super) fn rest(&mut self, until: Instant) {
        self.rest_until = Some(until);
        self.off = 0;
    }

    pub(super) fn start_over(&mut self) {
        self.tries = 0;
        self.off = 0;
    }

    pub(super) fn gave_up(&self) -> bool {
        self.tries >= TRIES && self.off >= 2
    }

    /// Is a jump to be made for this gap? Only once it is seen twice.
    fn due(&mut self, now: Instant, gap: f64) -> bool {
        if self.rest_until.is_some_and(|until| now < until) {
            return false;
        }
        if gap.abs() < GAP {
            self.off = 0;
            if self.rest_until.is_none_or(|until| now > until + CALM) {
                self.tries = 0;
            }
            return false;
        }
        self.off = self.off.saturating_add(1);
        let due = self.off >= 2 && self.tries < TRIES;
        if due {
            self.tries += 1;
        }
        due
    }

    /// Our jump took `took` and landed `late` seconds behind the others.
    fn learn(&mut self, took: Duration, late: f64) {
        if took < QUICK_JUMP {
            self.lead = (self.lead + late / 2.0).clamp(0.0, LEAD_AT_MOST);
        }
    }
}

impl Viewer {
    /// The player says where it is.
    pub(crate) fn sampled(&mut self, now: Instant, sample: &PlayerSample) -> Vec<Out> {
        let mut out = Vec::new();
        self.hold_orders(now, sample, &mut out);
        if self.length.of_another(now, sample.duration) {
            self.motion.forget();
            self.odd = Default::default();
            return out;
        }
        let Some(step) = self.motion.follow(now, sample) else {
            return out;
        };
        let moving = self.motion.moving_for(now);
        self.begun |= moving > 0.4;
        self.report(now, sample, &mut out);
        let settled = self.orders.settle(now, sample, &step);
        if let Some(asked_at) = settled.jumped {
            let late = self.target(now) - sample.position.as_secs_f64();
            let took = now.saturating_duration_since(asked_at);
            self.catching.learn(took, late);
        }
        if !self.begun || self.shown == PlayerShown::Hidden {
            return out;
        }
        if settled.quiet {
            self.person(now, sample, &step, &mut out);
        }
        self.catch_up(now, sample, &mut out);
        out
    }

    /// The video will not play. Told to the server if YouTube refuses it: it
    /// decides whether to skip (F536).
    pub(crate) fn failed(&self, fault: PlayerFault) -> Vec<Out> {
        match fault {
            PlayerFault::Refused => vec![Out::Report(PlaybackReport::Blocked)],
            PlayerFault::Broken | PlayerFault::NotStarted => Vec::new(),
        }
    }

    /// A pause or a "play" not taken is given again; off the screen, whatever starts it,
    /// it does not play (F533).
    fn hold_orders(&mut self, now: Instant, sample: &PlayerSample, out: &mut Vec<Out>) {
        let hidden = self.shown == PlayerShown::Hidden && !self.orders.pausing();
        let plays = sample.state == PlayerState::Playing;
        if plays && (hidden || self.orders.pause_ignored(now)) {
            self.order(now, Order::Pause, out);
        }
        if sample.state == PlayerState::Paused && self.orders.play_ignored(now) {
            self.order(now, Order::Play, out);
        }
    }

    fn report(&mut self, now: Instant, sample: &PlayerSample, out: &mut Vec<Out>) {
        self.length.follow_jumps(now, sample, self.begun);
        let told_by_all = self.duration.map(|known| known.get() as f64 / 1000.0);
        if !self.length.live && self.length.looks_live(now, sample, told_by_all) {
            self.length.live = true;
            out.push(Out::Report(PlaybackReport::Live));
        }
        let Some(length) = sample.duration.filter(|_| !self.length.live) else {
            return;
        };
        let seconds = length.as_secs_f64();
        let known = |told: f64| (told - seconds).abs() < LENGTH_CHANGED;
        if self.motion.moving_for(now) < PLAYS_AFTER || self.length.told.is_some_and(known) {
            return;
        }
        let ms = u64::try_from(length.as_millis()).unwrap_or(MAX_PLAYBACK_MS);
        let duration = PlaybackDuration::new(ms.clamp(1, MAX_PLAYBACK_MS)).ok();
        if let Some((duration_ms, position_ms)) = duration.zip(sent(sample.position)) {
            self.length.told = Some(seconds);
            out.push(Out::Report(PlaybackReport::Playing {
                duration_ms,
                position_ms,
            }));
        }
    }

    fn catch_up(&mut self, now: Instant, sample: &PlayerSample, out: &mut Vec<Out>) {
        let settled = self.motion.moving_for(now) >= 0.4
            && !self.orders.waiting()
            && !self.odd.jumping()
            && !self.alone;
        if !settled || !self.all_play() {
            return;
        }
        let gap = sample.position.as_secs_f64() - self.target(now);
        if self.catching.due(now, gap) {
            self.jump(now, 0.0, out);
        }
    }
}
