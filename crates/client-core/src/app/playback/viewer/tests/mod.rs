//! The rules against a simulated YouTube player, on a false clock: it loads
//! after each start and jump, and shows an advertisement when told to.

mod following;
mod gestures;
mod reports;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    PlaybackAction, PlaybackClock, PlaybackDuration, PlaybackPosition, PlaybackReport,
    PlaybackSpeed, PlaybackState,
};

use super::super::control::Control;
use super::{Following, HeardClock, Out, Viewer};
use crate::player::{PlayerOrder, PlayerSample, PlayerShown, PlayerState};

/// Time between two samples, that of the client.
const POLL: Duration = Duration::from_millis(250);

/// Length of the video, in seconds.
const LENGTH: f64 = 212.0;

/// A player that plays, loads, and does what a person does in it.
struct Sim {
    position: f64,
    state: PlayerState,
    speed: u32,
    length: f64,
    /// Time each start and each jump takes.
    loads_in: f64,
    /// Loading left.
    loading: f64,
    /// Advertisement left; the length and the position are its own.
    advert: f64,
    orders: Vec<PlayerOrder>,
}

impl Sim {
    fn new() -> Self {
        Self {
            position: 0.0,
            state: PlayerState::Cued,
            speed: 100,
            length: LENGTH,
            loads_in: 0.5,
            loading: 0.0,
            advert: 0.0,
            orders: Vec::new(),
        }
    }

    fn play(&mut self) {
        if self.state != PlayerState::Playing {
            self.state = PlayerState::Loading;
            self.loading = self.loads_in;
        }
    }

    fn pause(&mut self) {
        self.state = PlayerState::Paused;
    }

    /// As YouTube: a player that never started then starts.
    fn seek(&mut self, to: f64) {
        self.position = to.min(self.length);
        if self.state != PlayerState::Paused {
            self.state = PlayerState::Loading;
            self.loading = self.loads_in;
        }
    }

    fn take(&mut self, order: PlayerOrder) {
        self.orders.push(order);
        match order {
            PlayerOrder::Play => self.play(),
            PlayerOrder::Pause => self.pause(),
            PlayerOrder::Seek(to) => self.seek(to.as_secs_f64()),
            PlayerOrder::SetSpeed(speed) => self.speed = speed.percent(),
            PlayerOrder::Mute | PlayerOrder::Unmute | PlayerOrder::Sample => {}
        }
    }

    fn advance(&mut self, elapsed: f64) {
        if self.advert > 0.0 {
            self.advert -= elapsed;
        } else if self.state == PlayerState::Loading {
            self.loading -= elapsed;
            if self.loading <= 0.0 {
                self.state = PlayerState::Playing;
            }
        } else if self.state == PlayerState::Playing {
            self.position += elapsed * f64::from(self.speed) / 100.0;
            if self.position >= self.length {
                self.position = self.length;
                self.state = PlayerState::Ended;
            }
        }
    }

    fn sample(&self) -> PlayerSample {
        let advert = self.advert > 0.0;
        let (position, length, state) = if advert {
            (15.0 - self.advert, 15.0, PlayerState::Playing)
        } else {
            (self.position, self.length, self.state)
        };
        PlayerSample {
            position: Duration::from_secs_f64(position.max(0.0)),
            duration: (length > 0.0).then(|| Duration::from_secs_f64(length)),
            state,
            speed: self.speed,
            sound: None,
        }
    }
}

/// A viewer, its player and the time.
struct Bench {
    viewer: Viewer,
    sim: Sim,
    now: Instant,
    /// Clock of all, as the server last said it.
    all: HeardClock,
    controls: Vec<PlaybackAction>,
    reports: Vec<PlaybackReport>,
}

fn clock(state: PlaybackState, position: f64, now: Instant) -> HeardClock {
    HeardClock {
        clock: PlaybackClock {
            state,
            position_ms: PlaybackPosition::new((position * 1000.0) as u64).unwrap(),
            speed: PlaybackSpeed::Normal,
        },
        heard_at: now,
    }
}

impl Bench {
    /// A player opened while all are at `position`, not ready yet.
    fn opened(control: Control, state: PlaybackState, position: f64) -> Self {
        let now = Instant::now();
        let all = clock(state, position, now);
        Self {
            viewer: Viewer::new(all, length(), control, None),
            sim: Sim::new(),
            now,
            all,
            controls: Vec::new(),
            reports: Vec::new(),
        }
    }

    /// The same, ready, and followed for 10 s: with the others, and calm.
    fn playing(control: Control) -> Self {
        let mut bench = Self::opened(control, PlaybackState::Playing, 60.0);
        bench.ready();
        bench.run(12.0);
        assert!(bench.gap().abs() < 0.5, "{}", bench.gap());
        bench.sim.orders.clear();
        bench.reports.clear();
        assert_eq!(bench.controls, []);
        bench
    }

    fn ready(&mut self) {
        let length = self.sim.sample().duration;
        let out = self.viewer.player_ready(self.now, length);
        self.apply(out);
    }

    /// The server says this to everyone.
    fn all_go(&mut self, state: PlaybackState, position: f64) {
        self.all = clock(state, position, self.now);
        self.hear();
    }

    fn hear(&mut self) {
        let out = self.viewer.clock_heard(self.now, self.all, length());
        self.apply(out);
    }

    fn show(&mut self, shown: PlayerShown) {
        let out = self.viewer.set_shown(self.now, shown);
        self.apply(out);
    }

    fn apply(&mut self, out: Vec<Out>) {
        for one in out {
            match one {
                Out::Player(order) => self.sim.take(order),
                Out::Control(action) => self.controls.push(action),
                Out::Report(report) => self.reports.push(report),
            }
        }
    }

    fn run(&mut self, seconds: f64) {
        let until = self.now + Duration::from_secs_f64(seconds);
        while self.now < until {
            self.now += POLL;
            self.sim.advance(POLL.as_secs_f64());
            let out = self.viewer.sampled(self.now, &self.sim.sample());
            self.apply(out);
        }
    }

    /// Where all are.
    fn target(&self) -> f64 {
        super::position(&self.all, None, self.now).as_secs_f64()
    }

    /// Seconds between this player and the others.
    fn gap(&self) -> f64 {
        self.sim.position - self.target()
    }

    fn seeks(&self) -> usize {
        let seek = |order: &&PlayerOrder| matches!(order, PlayerOrder::Seek(_));
        self.sim.orders.iter().filter(seek).count()
    }
}

fn length() -> Option<PlaybackDuration> {
    PlaybackDuration::new((LENGTH * 1000.0) as u64).ok()
}
