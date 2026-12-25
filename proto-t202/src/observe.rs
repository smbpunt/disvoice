//! One window, one player, orders at given seconds, everything written down.
use std::cell::{Cell, RefCell};
use std::io::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use gpui::*;

use crate::{Args, Open, sys};

pub fn unix_ms() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.).unwrap_or(0.) }

#[derive(Default)]
pub struct Shared {
    pub player: RefCell<Option<sys::Player>>,
    pub paints: Cell<u64>,
    pub place: Cell<(f64, f64, f64, f64, f64)>,
    pub animate: Cell<bool>,
    /// What the guide says and asks, beside the player.
    pub panel: RefCell<Panel>,
    pub clicks: RefCell<Option<async_channel::Sender<String>>>,
    pub keys: Cell<u32>,
}

#[derive(Default, Clone)]
pub struct Panel { pub title: String, pub lines: Vec<String>, pub buttons: Vec<String> }

pub struct Root { pub shared: Rc<Shared>, pub text: SharedString, pub focus: Option<FocusHandle> }

impl Root {
    fn panel(&self) -> Option<Div> {
        let p = self.shared.panel.borrow().clone();
        if p.title.is_empty() { return None; }
        let mut side = div().w(px(340.)).h_full().flex().flex_col().gap_2().p_4().bg(rgb(0x2c3238)).child(div().text_size(px(18.)).child(p.title));
        for l in p.lines { side = side.child(div().child(l)); }
        for b in p.buttons {
            let (shared, name) = (self.shared.clone(), b.clone());
            side = side.child(div().id(SharedString::from(b.clone())).px_3().py_2().bg(rgb(0x3b6ee0)).cursor_pointer().child(b)
                .on_click(move |_, _, _| if let Some(c) = &*shared.clicks.borrow() { let _ = c.try_send(name.clone()); }));
        }
        Some(side)
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.shared.animate.get() { window.request_animation_frame(); }
        let (count, place, keys, back) = (self.shared.clone(), self.shared.clone(), self.shared.clone(), self.shared.clone());
        let step = (self.shared.paints.get() % 200) as f32;
        let mut root = div().size_full().flex().bg(rgb(0x202428)).text_color(rgb(0xffffff)).text_size(px(13.));
        if let Some(f) = &self.focus {
            root = root.track_focus(f)
                .on_key_down(move |_, _, _| keys.keys.set(keys.keys.get() + 1))
                // macOS: gpui's view never takes the keyboard back by itself.
                .on_mouse_down(MouseButton::Left, move |_, _, _| if cfg!(target_os = "macos") && let Some(p) = &*back.player.borrow() { p.focus_client(); });
        }
        root.children(self.panel()).child(div().flex_1().h_full().flex().flex_col()
            .child(div().h(px(40.)).flex().items_center().px_3().child(self.text.clone())
                .child(canvas(|_, _, _| {}, move |_, _, _, _| count.paints.set(count.paints.get() + 1)).absolute().size_0()))
            .child(div().h(px(6.)).w(px(20. + step)).bg(rgb(0x40c0ff)))
            .child(div().flex_1().m_2().border_4().border_color(rgb(0xff4040)).child(
                canvas(|_, _, _| {}, move |b, _, window, _| {
                    let scale = window.scale_factor() as f64;
                    let r = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
                    let now = (f32::into(r.0), f32::into(r.1), f32::into(r.2), f32::into(r.3), scale);
                    if place.place.replace(now) != now && let Some(p) = &*place.player.borrow() { p.set_frame(now.0, now.1, now.2, now.3, now.4); }
                }).size_full())))
    }
}

pub fn run(args: Args) -> Result<()> {
    let out = args.get("out").unwrap_or_else(|| "observe.jsonl".into());
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    let seconds = args.num("seconds", 30.);
    let open = Open {
        video: args.get("video").unwrap_or_default(),
        start: args.num("start", 0.) as u32,
        volume: args.num("volume", 1.) as u32,
        raw: args.has("raw"),
        offline: args.has("offline"),
        polled: args.has("poll"),
        awake: args.has("awake"),
        no_referrer: args.has("no-referrer"),
        anonymous: args.has("anonymous"),
        simulated: args.has("simulated"),
        owned: args.has("owned"),
    };
    // `SECOND:order`; an order is `!verb` for the window, else a script.
    let mut orders: Vec<(f64, String)> = args.all("at").iter().filter_map(|a| a.split_once(':').map(|(t, j)| (t.parse().unwrap_or(0.), j.to_string()))).collect();
    orders.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (w, h) = (args.num("width", 900.) as f32, args.num("height", 600.) as f32);
    let autoplay = !args.has("no-play");
    let animate = args.has("animate");
    let poll = args.has("poll");
    let (x, y) = (args.num("x", 40.) as f32, args.num("y", 40.) as f32);
    Application::new().run(move |cx: &mut App| {
        let shared = Rc::new(Shared::default());
        shared.animate.set(animate);
        let s = shared.clone();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) })),
            focus: false,
            ..Default::default()
        };
        let window = cx.open_window(options, move |_, cx| cx.new(|_| Root { shared: s, text: "Disvoice T202".into(), focus: None })).expect("window");
        let (tx, rx) = async_channel::unbounded::<String>();
        let (s, opened) = (shared.clone(), Instant::now());
        window.update(cx, |_, window, _| match sys::Player::open(window, &open, tx.clone()) {
            Ok(p) => {
                let f = s.place.get();
                p.front();
                if f.2 > 0. { p.set_frame(f.0, f.1, f.2, f.3, f.4); }
                *s.player.borrow_mut() = Some(p);
            }
            Err(e) => { let _ = tx.try_send(serde_json::json!({"k": "host", "m": format!("open failed {e:#}")}).to_string()); }
        }).ok();
        let handle: AnyWindowHandle = window.into();
        let note = tx.clone();
        let log = move |m: String| { let _ = note.try_send(serde_json::json!({"k": "host", "m": m}).to_string()); };
        cx.spawn(async move |cx| {
            let mut next = orders.into_iter().peekable();
            let mut polled = Instant::now();
            let (mut last, mut paints, mut left) = (Instant::now(), 0, None::<(Instant, Vec<(String, i32)>)>);
            loop {
                cx.background_executor().timer(Duration::from_millis(20)).await;
                let t = opened.elapsed().as_secs_f64();
                if poll && polled.elapsed() > Duration::from_millis(250) { polled = Instant::now(); if let Some(p) = &*shared.player.borrow() { p.eval("sample()"); } }
                while let Ok(text) = rx.try_recv() {
                    if autoplay && text.starts_with("{\"k\":\"ready\"") && let Some(p) = &*shared.player.borrow() { p.eval("player.playVideo()"); }
                    let _ = writeln!(file, "{{\"rt\":{t:.3},\"wall\":{:.0},{}", unix_ms(), &text[1..]);
                }
                while next.peek().is_some_and(|(at, _)| *at <= t) {
                    let (_, order) = next.next().unwrap_or_default();
                    log(format!("order {order}"));
                    let words: Vec<&str> = order.split(' ').collect();
                    match words[0] {
                        "!close" => if let Some(p) = shared.player.borrow_mut().take() {
                            left = Some((Instant::now(), p.processes()));
                            p.close();
                        },
                        "!hide" => if let Some(p) = &*shared.player.borrow() { p.set_visible(false) },
                        "!show" => if let Some(p) = &*shared.player.borrow() { p.set_visible(true) },
                        "!focus-player" => if let Some(p) = &*shared.player.borrow() { p.focus_player() },
                        "!focus-client" => if let Some(p) = &*shared.player.borrow() { p.focus_client() },
                        "!size" => { let _ = cx.update_window(handle, |_, w, _| w.resize(size(px(words[1].parse().unwrap_or(900.)), px(words[2].parse().unwrap_or(600.))))); },
                        "!animate" => { shared.animate.set(words[1] == "1"); let _ = cx.update_window(handle, |_, w, _| w.refresh()); },
                        "!minimize" => { let _ = cx.update_window(handle, |_, w, _| w.minimize_window()); },
                        "!restore" => if let Some(p) = &*shared.player.borrow() { p.front(); let _ = p.restore(); },
                        "!activate" => { let _ = cx.update(|cx| cx.activate(true)); },
                        _ => if let Some(p) = &*shared.player.borrow() { p.eval(&order) },
                    }
                }
                if last.elapsed() > Duration::from_secs(1) {
                    let fps = (shared.paints.get() - paints) as f64 / last.elapsed().as_secs_f64();
                    (last, paints) = (Instant::now(), shared.paints.get());
                    if let Some(p) = &*shared.player.borrow() {
                        let mem: Vec<String> = p.processes().iter().map(|(n, pid)| match sys::usage(*pid) { Some((m, c)) => format!("{n}={m:.0}MB/{c:.2}s"), None => format!("{n}=gone") }).collect();
                        log(format!("fps={fps:.0} {} {}", p.facts(), mem.join(" ")));
                    } else if let Some((since, pids)) = &left {
                        let mem: Vec<String> = pids.iter().map(|(n, pid)| match sys::usage(*pid) { Some((m, _)) => format!("{n}={m:.0}MB"), None => format!("{n}=gone") }).collect();
                        log(format!("closed for {:.0} s: {}", since.elapsed().as_secs_f64(), mem.join(" ")));
                    }
                    if let Some((m, c)) = sys::usage(std::process::id() as i32) { log(format!("client={m:.0}MB/{c:.2}s")); }
                    #[cfg(target_os = "macos")]
                    if sys::idle() < 5. { log("someone is back: closing".into()); let _ = file.flush(); std::process::exit(4); }
                    let _ = file.flush();
                }
                if t > seconds { let _ = file.flush(); let _ = cx.update(|cx| cx.quit()); break; }
            }
        }).detach();
    });
    Ok(())
}
