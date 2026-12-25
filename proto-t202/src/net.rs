//! The small server: one clock, one line of JSON per message.
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::rules::Clock;

struct State { speed: f64, clock: Clock, since: Instant, watchers: Vec<bool> }
impl State {
    /// The clock as of now.
    fn now(&self) -> Clock {
        match self.clock { Clock::Playing { pos, speed } => Clock::Playing { pos: pos + speed * self.since.elapsed().as_secs_f64(), speed }, c => c }
    }
    fn set(&mut self, c: Clock) { (self.clock, self.since) = (c, Instant::now()); }
    fn control(&mut self, v: &Value) {
        // Kept through a pause.
        if let Clock::Playing { speed, .. } = self.clock { self.speed = speed }
        let speed_now = self.speed;
        let here = match self.now() { Clock::Playing { pos, .. } | Clock::Paused { pos } | Clock::Waiting { pos } | Clock::Loading { pos } => pos };
        let pos = v["pos"].as_f64().unwrap_or(here);
        let playing = matches!(self.clock, Clock::Playing { .. });
        match v["action"].as_str() {
            Some("pause") if playing => self.set(Clock::Paused { pos }),
            Some("resume") => self.set(Clock::Playing { pos, speed: speed_now }),
            Some("seek") if playing => self.set(Clock::Playing { pos, speed: speed_now }),
            Some("seek") => self.set(Clock::Paused { pos }),
            Some("speed") if playing => self.set(Clock::Playing { pos: here, speed: v["speed"].as_f64().unwrap_or(1.) }),
            _ => {}
        }
    }
}

enum In { Join(TcpStream), Line(usize, String), Left(usize), Order(Value) }

/// Serves until the process ends. `delay`: one way, in seconds.
pub fn serve(listener: TcpListener, delay: f64, orders: Vec<(f64, Value)>, log: impl Fn(String) + Send + 'static) {
    let (tx, rx) = channel::<In>();
    let accept = tx.clone();
    std::thread::spawn(move || for s in listener.incoming().flatten() { let _ = s.set_nodelay(true); let _ = accept.send(In::Join(s)); });
    let later = tx.clone();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        for (at, v) in orders {
            std::thread::sleep(Duration::from_secs_f64((at - t0.elapsed().as_secs_f64()).max(0.)));
            let _ = later.send(In::Order(v));
        }
    });
    std::thread::spawn(move || {
        let mut st = State { speed: 1., clock: Clock::Waiting { pos: 0. }, since: Instant::now(), watchers: vec![] };
        let mut outs: Vec<Sender<(Instant, String)>> = vec![];
        for m in rx {
            let before = st.clock;
            match m {
                In::Join(s) => {
                    let id = outs.len();
                    let (otx, orx) = channel::<(Instant, String)>();
                    outs.push(otx);
                    st.watchers.push(false);
                    let (mut w, back) = (s.try_clone().expect("socket"), tx.clone());
                    std::thread::spawn(move || for (at, l) in orx { std::thread::sleep(at.saturating_duration_since(Instant::now())); if writeln!(w, "{l}").is_err() { break } });
                    std::thread::spawn(move || {
                        for l in BufReader::new(s).lines().map_while(Result::ok) { std::thread::sleep(Duration::from_secs_f64(delay)); let _ = back.send(In::Line(id, l)); }
                        let _ = back.send(In::Left(id));
                    });
                    let _ = outs[id].send((Instant::now() + Duration::from_secs_f64(delay), json!({"clock": st.now()}).to_string()));
                }
                In::Left(id) => { st.watchers[id] = false; if !st.watchers.contains(&true) { let pos = match st.now() { Clock::Playing { pos, .. } | Clock::Paused { pos } | Clock::Waiting { pos } | Clock::Loading { pos } => pos }; st.set(Clock::Waiting { pos }); } }
                In::Order(v) => { log(format!("server order {v}")); st.control(&v); }
                In::Line(id, l) => {
                    log(format!("from {id}: {l}"));
                    let v: Value = serde_json::from_str(&l).unwrap_or_default();
                    match (v["q"].as_str(), v["report"].as_str()) {
                        (Some("watch"), _) => { st.watchers[id] = true; if let Clock::Waiting { pos } = st.clock { st.set(Clock::Loading { pos }); } }
                        (Some("report"), Some("playing")) => if matches!(st.clock, Clock::Loading { .. }) { st.set(Clock::Playing { pos: v["pos"].as_f64().unwrap_or(0.), speed: 1. }); },
                        (Some("control"), _) => st.control(&v),
                        _ => {}
                    }
                }
            }
            if st.clock != before {
                log(format!("clock {:?}", st.clock));
                for o in &outs { let _ = o.send((Instant::now() + Duration::from_secs_f64(delay), json!({"clock": st.now()}).to_string())); }
            }
        }
    });
}
