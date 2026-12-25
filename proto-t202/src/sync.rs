//! One client: a window, a player, the rules, a connection to the server.
use std::cell::RefCell;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpStream;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::*;
use serde_json::{Value, json};

use crate::observe::{Root, Shared, unix_ms};
use crate::rules::{Clock, Engine, Knobs, Out, Sample};
use crate::{Args, Open, sys};

pub struct Client {
    pub shared: Rc<Shared>,
    pub engine: RefCell<Engine>,
    pub window: AnyWindowHandle,
    pub name: String,
    rx: async_channel::Receiver<String>,
    pub tx: async_channel::Sender<String>,
    server: RefCell<TcpStream>,
    from_server: async_channel::Receiver<String>,
    out: RefCell<std::io::BufWriter<std::fs::File>>,
    t0: Instant,
    asked: std::cell::Cell<f64>,
    /// Page time in ms, position, state.
    pub seen: RefCell<Vec<(f64, f64, i32)>>,
    /// Page times of what disturbs a comparison.
    pub marks: RefCell<Vec<f64>>,
    pub gestures: RefCell<Vec<String>>,
    /// Last sample: state, position, length, muted, quality.
    pub last: RefCell<Value>,
    pub errors: RefCell<Vec<i64>>,
    pub others: RefCell<Vec<String>>,
}

pub struct Setup { pub name: String, pub port: u16, pub control: bool, pub open: Open, pub bounds: Bounds<Pixels>, pub file: String, pub knobs: Knobs }

impl Client {
    pub fn open(cx: &mut App, set: Setup) -> Result<Rc<Self>> {
        let shared = Rc::new(Shared::default());
        let s = shared.clone();
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(set.bounds)), focus: false, ..Default::default() };
        let title = format!("Disvoice T202 — {}{}", set.name, if set.control { " (contrôle)" } else { "" });
        let window = cx.open_window(options, move |_, cx| cx.new(|cx| Root { shared: s, text: title.into(), focus: Some(cx.focus_handle()) }))?;
        let (tx, rx) = async_channel::unbounded::<String>();
        let s = shared.clone();
        let player_tx = tx.clone();
        window.update(cx, |_, window, _| -> Result<()> {
            let p = sys::Player::open(window, &set.open, player_tx)?;
            p.front();
            let f = s.place.get();
            if f.2 > 0. { p.set_frame(f.0, f.1, f.2, f.3, f.4); }
            *s.player.borrow_mut() = Some(p);
            Ok(())
        })??;
        let server = TcpStream::connect(("127.0.0.1", set.port))?;
        server.set_nodelay(true)?;
        let (stx, from_server) = async_channel::unbounded();
        let read = BufReader::new(server.try_clone()?);
        std::thread::spawn(move || for l in read.lines().map_while(Result::ok) { if stx.send_blocking(l).is_err() { break } });
        let client = Rc::new(Self {
            shared, engine: RefCell::new(Engine::new(set.control, set.knobs)), window: window.into(), name: set.name, rx, tx,
            server: RefCell::new(server), from_server, out: RefCell::new(std::io::BufWriter::new(std::fs::File::create(set.file)?)), t0: Instant::now(), asked: std::cell::Cell::new(0.),
            seen: RefCell::default(), marks: RefCell::default(), gestures: RefCell::default(), last: RefCell::default(), errors: RefCell::default(), others: RefCell::default(),
        });
        Ok(client)
    }
    pub fn now(&self) -> f64 { self.t0.elapsed().as_secs_f64() }
    pub fn log(&self, k: &str, v: Value) {
        let _ = writeln!(self.out.borrow_mut(), "{}", json!({"rt": self.now(), "wall": unix_ms(), "k": k, "v": v}));
    }
    pub fn flush(&self) { let _ = self.out.borrow_mut().flush(); }
    pub fn apply(&self, outs: Vec<Out>) {
        for o in outs {
            if !matches!(o, Out::Note(_)) { self.marks.borrow_mut().push(unix_ms()); }
            match o {
                Out::Js(js) => { self.log("ours", json!(js)); if let Some(p) = &*self.shared.player.borrow() { p.eval(&js); } }
                Out::Send(v) => { self.log("sent", v.clone()); let _ = writeln!(self.server.borrow_mut(), "{v}"); }
                Out::Note(n) => { if let Some(g) = n.strip_prefix("GESTURE ") { self.gestures.borrow_mut().push(g.into()); } self.log("note", json!(n)) }
            }
        }
    }
    /// Everything received since the last call.
    pub fn turn(&self) {
        if self.now() - self.asked.get() >= 0.25 { self.asked.set(self.now()); if let Some(p) = &*self.shared.player.borrow() { p.eval("sample()"); } }
        while let Ok(l) = self.from_server.try_recv() {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            if let Ok(c) = serde_json::from_value::<Clock>(v["clock"].clone()) {
                self.marks.borrow_mut().push(unix_ms());
                self.log("clock", v["clock"].clone());
                let outs = self.engine.borrow_mut().on_clock(self.now(), c);
                self.apply(outs);
            }
        }
        while let Ok(l) = self.rx.try_recv() {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            let now = self.now();
            let outs = match v["k"].as_str() {
                Some("ready") => self.engine.borrow_mut().on_ready(now, v["d"].as_f64().unwrap_or(0.)),
                Some("sample") => {
                    let outs = serde_json::from_value::<Sample>(v.clone()).map(|x| self.engine.borrow_mut().on_sample(now, x)).unwrap_or_default();
                    if let (Some(at), Some(t), Some(s)) = (v["now"].as_f64(), v["t"].as_f64(), v["s"].as_i64()) {
                        self.seen.borrow_mut().push((at, t, s as i32));
                        if s != 1 { self.marks.borrow_mut().push(at); }
                    }
                    *self.last.borrow_mut() = v.clone();
                    let mut v = v.clone();
                    v["target"] = json!(self.engine.borrow().target(now));
                    self.log("sample", v);
                    self.apply(outs);
                    continue;
                }
                Some("rate") => self.engine.borrow_mut().on_rate(now, v["r"].as_f64().unwrap_or(1.)),
                _ => vec![],
            };
            match v["k"].as_str() {
                Some("error") => self.errors.borrow_mut().push(v["code"].as_i64().unwrap_or(0)),
                Some("host" | "escape" | "offline" | "raw-key") => self.others.borrow_mut().push(v["m"].as_str().or(v["k"].as_str()).unwrap_or("").to_string()),
                _ => {}
            }
            self.log(v["k"].as_str().unwrap_or("?"), v.clone());
            self.apply(outs);
        }
    }
    /// An order of a test. `ours:` goes through the rules, the rest is a
    /// gesture of a person: the rules are not told.
    pub fn test(&self, order: &str, cx: &mut AsyncApp) {
        self.log("test", json!(order));
        match order {
            "!hide" => { if let Some(p) = &*self.shared.player.borrow() { p.set_visible(false); } let o = self.engine.borrow_mut().on_shown(self.now(), false); self.apply(o); }
            "!show" => { if let Some(p) = &*self.shared.player.borrow() { p.set_visible(true); } let o = self.engine.borrow_mut().on_shown(self.now(), true); self.apply(o); }
            "!close" => { if let Some(p) = self.shared.player.borrow_mut().take() { p.close(); } }
            _ if order.starts_with("!size") => {
                let w: Vec<f32> = order.split(' ').skip(1).filter_map(|x| x.parse().ok()).collect();
                let _ = cx.update_window(self.window, |_, win, _| win.resize(size(px(w[0]), px(w[1]))));
            }
            _ if order.starts_with("ours:") => { let _ = writeln!(self.server.borrow_mut(), "{}", &order[5..]); }
            #[cfg(target_os = "macos")]
            _ if order.starts_with("!stop-net") || order.starts_with("!cont-net") => {
                if let Some(p) = &*self.shared.player.borrow() { for (n, pid) in p.processes() { if n == "net" { unsafe { libc::kill(pid, if order.starts_with("!stop") { libc::SIGSTOP } else { libc::SIGCONT }); } } } }
            }
            js => if let Some(p) = &*self.shared.player.borrow() { p.eval(js) },
        }
    }
}

/// Gaps in seconds between two clients, both playing; `calm`: more than
/// three seconds after any order or loading of either.
pub fn gaps(a: &Client, b: &Client, calm: bool) -> Vec<f64> {
    let (a_seen, b_seen) = (a.seen.borrow(), b.seen.borrow());
    let marks: Vec<f64> = a.marks.borrow().iter().chain(b.marks.borrow().iter()).copied().collect();
    let mut out: Vec<f64> = b_seen.iter().filter(|x| x.2 == 1).filter_map(|x| {
        let i = a_seen.partition_point(|y| y.0 < x.0);
        let (p, q) = (a_seen.get(i.checked_sub(1)?)?, a_seen.get(i)?);
        if p.2 != 1 || q.2 != 1 || q.1 < p.1 || q.1 - p.1 > 2. || q.0 - p.0 > 1000. { return None; }
        if calm && marks.iter().any(|m| (0. ..3000.).contains(&(x.0 - m))) { return None; }
        Some((x.1 - (p.1 + (q.1 - p.1) * (x.0 - p.0) / (q.0 - p.0).max(1.))).abs())
    }).collect();
    out.sort_by(f64::total_cmp);
    out
}

pub fn run(args: Args) -> Result<()> {
    let port = args.num("port", 47202.) as u16;
    let seconds = args.num("seconds", 60.);
    let pairs = |n: &str| -> Vec<(f64, String)> { let mut v: Vec<_> = args.all(n).iter().filter_map(|a| a.split_once('=').map(|(t, j)| (t.parse().unwrap_or(0.), j.to_string()))).collect(); v.sort_by(|a: &(f64, String), b| a.0.total_cmp(&b.0)); v };
    if args.has("serve") {
        let orders = pairs("server-at").into_iter().map(|(t, v)| (t, serde_json::from_str(&v).unwrap_or_default())).collect();
        let f = std::sync::Mutex::new(std::fs::File::create(args.get("server-out").unwrap_or("server.log".into()))?);
        crate::net::serve(std::net::TcpListener::bind(("127.0.0.1", port))?, args.num("delay", 40.) / 1000., orders, move |m| { if let Ok(mut f) = f.lock() { let _ = writeln!(f, "{:.0} {m}", unix_ms()); } });
    }
    let set = Setup {
        name: args.get("name").unwrap_or("A".into()), port, control: args.has("control"),
        open: Open { video: args.get("video").unwrap_or_default(), volume: args.num("volume", 1.) as u32, owned: args.has("owned"), polled: true, ..Default::default() },
        bounds: Bounds { origin: point(px(args.num("x", 20.) as f32), px(args.num("y", 40.) as f32)), size: size(px(args.num("width", 720.) as f32), px(args.num("height", 480.) as f32)) },
        file: args.get("out").unwrap_or("client.jsonl".into()),
        knobs: Knobs { gap: args.num("gap", 0.5), rest: args.num("rest", 5.), lead: !args.has("no-lead"), settle: args.num("settle", 0.45) },
    };
    let orders = pairs("at");
    Application::new().run(move |cx: &mut App| {
        let client = match Client::open(cx, set) { Ok(c) => c, Err(e) => { eprintln!("{e:#}"); std::process::exit(2) } };
        cx.spawn(async move |cx| {
            let mut next = orders.into_iter().peekable();
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(15)).await;
                client.turn();
                while next.peek().is_some_and(|(at, _)| *at <= client.now()) { let (_, o) = next.next().unwrap_or_default(); client.test(&o, cx); }
                if last.elapsed() > Duration::from_secs(2) {
                    last = Instant::now();
                    if let Some(p) = &*client.shared.player.borrow() { client.log("facts", json!(p.facts())); }
                    client.flush();
                    #[cfg(target_os = "macos")]
                    if sys::idle() < 5. { client.test("!cont-net", cx); client.log("host", json!("someone is back")); client.flush(); std::process::exit(4); }
                }
                if client.now() > seconds { client.test("!cont-net", cx); client.flush(); let _ = cx.update(|cx| cx.quit()); break; }
            }
        }).detach();
    });
    Ok(())
}
