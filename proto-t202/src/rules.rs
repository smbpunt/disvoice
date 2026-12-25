//! What a client does with the shared clock and with what its player says.
//! Pure: seconds in, orders out.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Clock {
    Waiting { pos: f64 },
    Loading { pos: f64 },
    Paused { pos: f64 },
    Playing { pos: f64, speed: f64 },
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Sample {
    pub t: Option<f64>,
    pub d: Option<f64>,
    pub s: Option<i32>,
    pub r: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum Out {
    Js(String),
    Send(Value),
    Note(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Want { Play, Pause, Seek(f64), Rate(f64) }

#[derive(Clone, Copy, Debug)]
struct Prev { at: f64, t: f64, s: i32 }

pub struct Knobs { pub gap: f64, pub rest: f64, pub lead: bool, pub settle: f64 }
impl Default for Knobs { fn default() -> Self { Self { gap: 0.5, rest: 5., lead: true, settle: 0.45 } } }

pub struct Engine {
    pub knobs: Knobs,
    pub control: bool,
    pub start: f64,
    clock: Clock,
    anchor: f64,
    /// Orders given to the player and not seen done: their echo is ours.
    pending: Vec<(Want, f64)>,
    prev: Option<Prev>,
    /// Since when the position has been moving at its pace.
    moving: Option<f64>,
    /// The video has really played: what comes before is loading.
    begun: bool,
    /// Since when a pause nobody ordered has lasted.
    odd_pause: Option<f64>,
    /// A jump nobody ordered, waiting to be seen going on from there.
    odd_jump: Option<(f64, f64)>,
    reported: Option<f64>,
    ready: bool,
    pub shown: bool,
    pub alone: bool,
    off: u32,
    rest_until: f64,
    pub fails: u32,
    /// Seconds a jump takes to start again here, learnt.
    cost: f64,
    sought: Option<f64>,
    live_said: bool,
    /// Our jump arrived, and is loading: the position stays right there.
    landed: bool,
    rate: f64,
    cued_without_length: bool,
}

impl Engine {
    pub fn new(control: bool, knobs: Knobs) -> Self {
        Self { knobs, control, start: 0., clock: Clock::Waiting { pos: 0. }, anchor: 0., pending: vec![], prev: None, moving: None, begun: false,
            odd_pause: None, odd_jump: None, reported: None, ready: false, shown: true, alone: false, off: 0, rest_until: 0., fails: 0, cost: 0.5, sought: None, live_said: false, landed: false, rate: 1., cued_without_length: false }
    }
    pub fn target(&self, now: f64) -> f64 {
        match self.clock { Clock::Playing { pos, speed } => pos + speed * (now - self.anchor), Clock::Waiting { pos } | Clock::Loading { pos } | Clock::Paused { pos } => pos }
    }
    fn speed(&self) -> f64 { if let Clock::Playing { speed, .. } = self.clock { speed } else { 1. } }
    fn order(&mut self, now: f64, w: Want, out: &mut Vec<Out>) {
        self.pending.retain(|(p, _)| std::mem::discriminant(p) != std::mem::discriminant(&w));
        if matches!(w, Want::Play | Want::Pause) { self.pending.retain(|(p, _)| !matches!(p, Want::Play | Want::Pause)); }
        self.pending.push((w, now));
        self.odd_pause = None;
        self.odd_jump = None;
        out.push(Out::Js(match w {
            Want::Play => "player.playVideo()".into(),
            Want::Pause => "player.pauseVideo()".into(),
            Want::Seek(x) => format!("player.seekTo({x:.3},true)"),
            Want::Rate(r) => format!("player.setPlaybackRate({r})"),
        }));
    }
    pub fn on_ready(&mut self, now: f64, d: f64) -> Vec<Out> {
        self.ready = true;
        self.cued_without_length = d == 0.;
        let mut out = vec![Out::Send(json!({"q": "watch"}))];
        // A latecomer opens where the others are.
        if self.target(now) > 1. { self.cost += 0.5; self.jump(now, &mut out); self.cost -= 0.5; }
        self.follow(now, &mut out);
        out
    }
    pub fn on_clock(&mut self, now: f64, clock: Clock) -> Vec<Out> {
        let (before, old_speed) = (self.target(now), self.speed());
        let was_playing = matches!(self.clock, Clock::Playing { .. });
        (self.clock, self.anchor) = (clock, now);
        let mut out = vec![];
        if self.ready {
            let jump = (self.target(now) - before).abs() > 0.5;
            let playing = matches!(clock, Clock::Playing { .. });
            if (jump || playing != was_playing) && let Some(p) = self.prev && (p.t - self.target(now)).abs() > self.knobs.gap && self.begun {
                self.rest_until = 0.;
                self.jump(now, &mut out);
            }
            if playing && (self.speed() != old_speed || !was_playing) && self.speed() != self.rate { let r = self.speed(); self.order(now, Want::Rate(r), &mut out); }
            self.follow(now, &mut out);
        }
        out
    }
    /// Hidden or shown again (F533): the pause is ours.
    pub fn on_shown(&mut self, now: f64, shown: bool) -> Vec<Out> {
        self.shown = shown;
        let mut out = vec![];
        if shown { self.jump(now, &mut out); }
        self.follow(now, &mut out);
        out
    }
    fn jump(&mut self, now: f64, out: &mut Vec<Out>) {
        let playing = matches!(self.clock, Clock::Playing { .. });
        let lead = if playing && self.knobs.lead { self.cost * self.speed() } else { 0. };
        let to = (self.target(now) + lead).max(0.);
        self.sought = Some(now);
        self.landed = false;
        self.rest_until = now + self.knobs.rest;
        self.off = 0;
        self.order(now, Want::Seek(to), out);
    }
    /// Play or pause as the clock says.
    fn follow(&mut self, now: f64, out: &mut Vec<Out>) {
        let s = self.prev.map_or(5, |p| p.s);
        let run = self.shown && !self.alone && matches!(self.clock, Clock::Playing { .. } | Clock::Loading { .. } | Clock::Waiting { .. });
        if run && s != 1 && s != 3 { self.order(now, Want::Play, out); }
        if !run && s != 2 { self.order(now, Want::Pause, out); }
    }
    pub fn on_sample(&mut self, now: f64, x: Sample) -> Vec<Out> {
        let mut out = vec![];
        let (Some(t), Some(d), Some(s)) = (x.t, x.d, x.s) else { return out };
        let r = x.r.unwrap_or(1.);
        let Some(p) = self.prev.replace(Prev { at: now, t, s }) else { return out };
        self.rate = r;
        let dt = (now - p.at).max(0.001);
        let step = t - p.t;
        let pace = s == 1 && step > 0.3 * r * dt && step < r * dt + 0.4;
        if !pace { self.moving = None } else if self.moving.is_none() { self.moving = Some(now) }
        let moving = self.moving.map_or(0., |m| now - m);
        if !self.begun && moving > 0.4 { self.begun = true; }

        // A live: no length once cued, and a first position nobody asked for,
        // or a position past the length.
        if !self.live_said && s == 1 && self.cued_without_length && (t > self.start + 30. || t > d + 2.) {
            self.live_said = true;
            out.push(Out::Send(json!({"q": "report", "report": "live"})));
        }
        // "It plays": moving for a second, again if the length changed.
        if moving >= 1. && d > 0. && self.reported.is_none_or(|w| (w - d).abs() >= 0.5) {
            self.reported = Some(d);
            out.push(Out::Send(json!({"q": "report", "report": "playing", "d": d, "pos": t})));
        }

        // Orders seen done.
        let target_now = self.target(now);
        let mut done_seek = false;
        if let Some((Want::Seek(to), _)) = self.pending.iter().find(|(w, _)| matches!(w, Want::Seek(_))) {
            if (t - to).abs() < 0.1 { self.landed = true; }
            // Landed, then elsewhere: somebody jumped while it loaded.
            else if self.landed && (step < -0.6 || step > r * dt + 0.9) { self.pending.clear(); self.sought = None; }
        }
        let quiet = self.pending.is_empty();
        self.pending.retain(|(w, at)| {
            let done = match w {
                Want::Play => pace,
                Want::Pause => s == 2 || s == 5 || s == 0,
                Want::Seek(to) => (t - to).abs() < 2. + (now - at) * r && (pace || s == 2),
                Want::Rate(q) => (r - q).abs() < 0.01,
            };
            if done && matches!(w, Want::Seek(_)) { done_seek = true; }
            // A pause and a rate never load; the others wait as long as they load.
            let late = now - at > if s == 3 || s == -1 { 60. } else { 4. };
            !(done || late)
        });
        if done_seek && let Some(at) = self.sought.take() {
            // What was lost between the order and the picture moving.
            let gap = target_now - t;
            // A long loading says nothing of the next jump.
            if now - at < 2. { self.cost = (self.cost + gap / 2.).clamp(0., 1.5); }
            out.push(Out::Note(format!("jump done in {:.2} s, gap {gap:.2}, lead now {:.2}", now - at, self.cost)));
        }

        // What a person did in the player.
        if self.begun && quiet && self.shown {
            let playing = matches!(self.clock, Clock::Playing { .. });
            // A pause: it lasts, and is not the end of the video.
            if s == 2 && playing && !self.alone && (d == 0. || t < d - 1.) {
                let since = *self.odd_pause.get_or_insert(now);
                if now - since >= self.knobs.settle { self.odd_pause = None; self.gesture("pause", t, &mut out); }
            } else { self.odd_pause = None; }
            if pace && moving > 0.2 && (matches!(self.clock, Clock::Paused { .. }) || self.alone) { self.gesture("resume", t, &mut out); }
            // A jump: backwards, or forwards faster than any playback. A
            // loading only makes the position late, never early nor back.
            if (step < -0.6 || step > r * dt + 0.9) && s != 0 { self.odd_jump = Some((now, t)); out.push(Out::Note(format!("jump seen {step:.2} state {s}"))); }
            else if let Some((at, to)) = self.odd_jump && now - at >= self.knobs.settle && (moving > 0.2 || s == 2) {
                self.odd_jump = None;
                let length_kept = self.reported.is_none_or(|w| (w - d).abs() < 1.5);
                if length_kept && (t - to).abs() < 3. { self.gesture("seek", t, &mut out); }
                else { out.push(Out::Note("jump not kept".into())); }
            }
        }

        // Catching up.
        if self.begun && self.shown && !self.alone && moving >= 0.4 && self.pending.is_empty() && self.odd_jump.is_none() && let Clock::Playing { .. } = self.clock && now >= self.rest_until {
            let gap = t - target_now;
            if gap.abs() >= self.knobs.gap { self.off += 1 } else { self.off = 0; if now > self.rest_until + 5. { self.fails = 0; } }
            if self.off >= 2 && self.fails < 3 {
                self.fails += 1;
                out.push(Out::Note(format!("catching up {gap:.2} s, try {}", self.fails)));
                self.jump(now, &mut out);
            }
        }
        out
    }
    pub fn on_rate(&mut self, now: f64, r: f64) -> Vec<Out> {
        let mut out = vec![];
        let ours = self.pending.iter().any(|(w, _)| matches!(w, Want::Rate(q) if (q - r).abs() < 0.01));
        self.rate = r;
        if ours || (r - self.speed()).abs() < 0.01 { return out; }
        if self.control && [1., 1.25, 1.5, 2.].contains(&r) {
            out.push(Out::Note(format!("GESTURE speed {r}")));
            out.push(Out::Send(json!({"q": "control", "action": "speed", "speed": r})));
        } else {
            out.push(Out::Note(format!("GESTURE speed {r} given back")));
            let want = self.speed();
            self.order(now, Want::Rate(want), &mut out);
        }
        out
    }
    fn gesture(&mut self, what: &str, t: f64, out: &mut Vec<Out>) {
        let now = self.prev.map_or(0., |p| p.at);
        out.push(Out::Note(format!("GESTURE {what} at {t:.2}")));
        if self.control {
            out.push(Out::Send(json!({"q": "control", "action": what, "pos": t})));
            // The answer of the server settles it.
            self.rest_until = now + 1.5;
            match (what, self.clock) {
                ("pause", _) => { self.clock = Clock::Paused { pos: t }; self.anchor = now; }
                ("resume", _) => { self.clock = Clock::Playing { pos: t, speed: self.rate }; self.anchor = now; }
                (_, Clock::Playing { speed, .. }) => { self.clock = Clock::Playing { pos: t, speed }; self.anchor = now; }
                _ => { self.clock = Clock::Paused { pos: t }; self.anchor = now; }
            }
        } else {
            match what {
                "pause" => self.alone = true,
                "resume" if self.alone => { self.alone = false; self.jump(now, out); }
                "resume" => self.order(now, Want::Pause, out),
                _ => self.jump(now, out),
            }
        }
    }
}
