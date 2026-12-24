//! T165 (g), by hand, macOS and Windows: is a window hidden by one of our
//! full screens? A main window and two "video" windows. Every 50 ms the
//! program reads the facts of the system, applies the two candidate rules
//! (`proto_t165_sys::rule`) and writes each change, with its time.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Application, Bounds, Context, IntoElement,
    ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowOptions, div, px, rgb,
    size,
};
use proto_t165::view::{button, system_handle};
use proto_t165_sys::rule::{Facts, hidden_by_activation, hidden_by_occlusion};
use proto_t165_sys::windows_facts::{Handle, Raw, listen, read, separate_spaces};

struct Tracked {
    name: String,
    handle: Handle,
    gpui: AnyWindowHandle,
    raw: Option<Raw>,
    activated: u64,
    verdicts: (bool, bool),
}

struct Desk {
    start: Instant,
    windows: Vec<Tracked>,
    rank: u64,
    /// Last event of the system, to date the verdict that follows.
    last_event: Option<(&'static str, Instant)>,
    lines: Vec<String>,
}

type Shared = Rc<RefCell<Desk>>;

impl Desk {
    fn say(&mut self, text: String) {
        let line = format!("{:8.3} s  {text}", self.start.elapsed().as_secs_f64());
        println!("{line}");
        self.lines.push(line);
        if self.lines.len() > 24 {
            self.lines.remove(0);
        }
    }

    /// One reading. The rules see the windows still open only.
    fn poll(&mut self) {
        self.windows.retain(|window| read(window.handle).is_some());
        for index in 0..self.windows.len() {
            let raw = read(self.windows[index].handle);
            let was = self.windows[index].raw.clone();
            if raw == was {
                continue;
            }
            let (before, now) = (was.is_some_and(|raw| raw.active), raw.as_ref().is_some_and(|raw| raw.active));
            if now && !before {
                self.rank += 1;
                self.windows[index].activated = self.rank;
            }
            if let Some(raw) = &raw {
                let text = format!(
                    "{} : écran {}, plein écran {}, réduite {}, visible {}, active {}, {}",
                    self.windows[index].name, raw.screen, raw.fullscreen, raw.minimized, raw.visible, raw.active, raw.extra
                );
                self.say(text);
            }
            self.windows[index].raw = raw;
        }
        let facts: Vec<Facts> = self
            .windows
            .iter()
            .map(|window| {
                let raw = window.raw.as_ref();
                Facts {
                    screen: raw.map_or(0, |raw| raw.screen),
                    fullscreen: raw.is_some_and(|raw| raw.fullscreen),
                    minimized: raw.is_some_and(|raw| raw.minimized),
                    visible: raw.is_some_and(|raw| raw.visible),
                    activated: window.activated,
                }
            })
            .collect();
        let separate = separate_spaces();
        for index in 0..self.windows.len() {
            let verdicts = (
                hidden_by_occlusion(&facts, index, separate),
                hidden_by_activation(&facts, index),
            );
            if verdicts != self.windows[index].verdicts {
                self.windows[index].verdicts = verdicts;
                let since = self.last_event.map_or(String::new(), |(name, at)| {
                    format!(", {} ms après « {name} »", at.elapsed().as_millis())
                });
                let word = |hidden| if hidden { "CACHÉE" } else { "visible" };
                let text = format!(
                    ">> {} : règle macOS (occlusion) {} ; règle Windows (activation) {}{since}",
                    self.windows[index].name, word(verdicts.0), word(verdicts.1)
                );
                self.say(text);
            }
        }
    }
}

struct Pane {
    name: String,
    desk: Shared,
}

impl Pane {
    fn open(name: &str, desk: &Shared, options: WindowOptions, cx: &mut App) {
        let (title, desk) = (name.to_owned(), Rc::clone(desk));
        let opened = cx.open_window(options, move |window, cx| {
            window.set_window_title(&title);
            let handle = system_handle(window);
            desk.borrow_mut().windows.push(Tracked {
                name: title.clone(),
                handle,
                gpui: window.window_handle(),
                raw: None,
                activated: 0,
                verdicts: (false, false),
            });
            // Out of the list before it goes: its view is about to be freed.
            let closing = Rc::clone(&desk);
            window.on_window_should_close(cx, move |_, _| {
                closing.borrow_mut().windows.retain(|window| window.handle != handle);
                true
            });
            cx.new(|_| Pane { name: title, desk })
        });
        if let Err(error) = opened {
            println!("fenêtre {name} refusée : {error:#}");
        }
    }

    /// As the client opens it: a new window, on the screen of this one.
    fn fullscreen_beside(&self, window: &mut Window, cx: &mut Context<Self>) {
        let display = window.display(cx);
        let bounds = display.as_ref().map(|display| display.bounds());
        let name = format!("Plein écran de {}", self.name);
        self.desk.borrow_mut().say(format!(
            "demande : {name}, écran {:?}",
            display.as_ref().map(|display| display.id())
        ));
        let options = WindowOptions {
            window_bounds: bounds.map(WindowBounds::Fullscreen),
            display_id: display.map(|display| display.id()),
            ..WindowOptions::default()
        };
        let desk = Rc::clone(&self.desk);
        cx.defer(move |cx| Pane::open(&name, &desk, options, cx));
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let desk = self.desk.borrow();
        let state = desk
            .windows
            .iter()
            .map(|w| format!("{} : occlusion {}, activation {}", w.name, w.verdicts.0, w.verdicts.1))
            .collect::<Vec<_>>();
        let main = self.name == "Disvoice";
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(6.))
            .p(px(12.))
            .bg(rgb(if main { 0x202028 } else { 0x14342b }))
            .text_color(rgb(0xffffff))
            .text_size(px(13.))
            .child(div().text_size(px(22.)).child(self.name.clone()))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(button("Plein écran (nouvelle fenêtre)", cx.listener(|pane, _, window, cx| {
                        pane.fullscreen_beside(window, cx);
                    })))
                    .child(button("Plein écran (cette fenêtre)", |_, window, _| {
                        window.toggle_fullscreen();
                    }))
                    .child(button("Fermer cette fenêtre", cx.listener(|pane, _, window, _| {
                        let own = window.window_handle();
                        pane.desk.borrow_mut().windows.retain(|w| w.gpui != own);
                        window.remove_window();
                    }))),
            )
            .child(format!("plein écran d'après gpui : {}", window.is_fullscreen()))
            .children(state)
            .children(
                desk.lines
                    .iter()
                    .filter(|_| main)
                    .cloned()
                    .map(|line| div().text_size(px(11.)).child(line)),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let desk: Shared = Rc::new(RefCell::new(Desk {
            start: Instant::now(),
            windows: Vec::new(),
            rank: 0,
            last_event: None,
            lines: Vec::new(),
        }));
        println!("écrans avec des espaces distincts : {}", separate_spaces());
        for display in cx.displays() {
            println!("écran {:?} : {:?}", display.id(), display.bounds());
        }
        for (index, name) in ["Vidéo A", "Vidéo B", "Disvoice"].into_iter().enumerate() {
            let mut bounds = Bounds::centered(None, size(px(900.), px(600.)), cx);
            bounds.origin.x += px(60. * index as f32 - 60.);
            bounds.origin.y += px(40. * index as f32 - 40.);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            };
            Pane::open(name, &desk, options, cx);
        }
        let heard = Rc::clone(&desk);
        listen(move |event, _| {
            // Can come while a window opens or closes: then only missed.
            if let Ok(mut desk) = heard.try_borrow_mut() {
                desk.last_event = Some((event, Instant::now()));
                desk.say(format!("   système : {event}"));
            }
        });
        let polled = Rc::clone(&desk);
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let lines = polled.borrow().lines.len();
                let last = polled.borrow().lines.last().cloned();
                polled.borrow_mut().poll();
                let changed = {
                    let desk = polled.borrow();
                    desk.lines.len() != lines || desk.lines.last() != last.as_ref()
                };
                if polled.borrow().windows.is_empty() {
                    let _ = cx.update(|cx| cx.quit());
                    break;
                }
                if changed {
                    let _ = cx.update(|cx| cx.refresh_windows());
                }
            }
        })
        .detach();
        cx.activate(true);
    });
}
