//! T165 (e), by hand, macOS, from the signed `.app` only
//! (`crates/proto-t165/bundle.sh picker`): system picker opened on the
//! screens or on the windows, preview of the choice, picker opened again
//! while a share is running, cancelled, late answer. Nothing leaves the
//! machine and nothing is written to disk but the log.

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use disvoice_client_core::media::{CaptureRequest, FrameSize, ScreenSource, probe_queue};
    use disvoice_platform::share::{PickedShare, ShareError, pick_kind};
    use gpui::{
        App, AppContext as _, Application, Bounds, Context, Entity, IntoElement,
        ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowOptions, div, px, rgb,
        size,
    };
    use proto_t165::view::{Feed, Live, button};
    use tokio::sync::{mpsc, watch};

    pub const BUNDLE: &str = "io.github.smbpunt.disvoice.proto.picker";

    /// A capture under way and what it gave.
    struct Running {
        /// Dropping it stops the capture.
        _screen: Box<dyn ScreenSource>,
        name: String,
        feed: Feed,
        images: watch::Receiver<(u64, Option<Instant>)>,
    }

    enum Event {
        Picked(u64, Instant, Result<PickedShare, ShareError>),
        Said(String),
    }

    struct Probe {
        events: mpsc::UnboundedSender<Event>,
        /// Number of the last opening: an answer to another one is late.
        opening: u64,
        preview: Option<(Running, Entity<Live>)>,
        shared: Option<(Running, Entity<Live>)>,
        lines: VecDeque<String>,
        start: Instant,
        permission_at_start: bool,
    }

    impl Probe {
        fn say(&mut self, text: impl Into<String>) {
            let line = format!("{:7.2} s  {}", self.start.elapsed().as_secs_f64(), text.into());
            println!("{line}");
            self.lines.push_back(line);
            if self.lines.len() > 16 {
                self.lines.pop_front();
            }
        }

        fn choose(&mut self, window: bool) {
            self.opening += 1;
            let number = self.opening;
            let sharing = self.shared.is_some();
            self.say(format!(
                "sélecteur n°{number} ouvert sur les {} (partage en cours : {sharing})",
                if window { "fenêtres" } else { "écrans" }
            ));
            let events = self.events.clone();
            pick_kind(
                window,
                BUNDLE,
                Box::new(move |result| {
                    let _ = events.send(Event::Picked(number, Instant::now(), result));
                }),
            );
        }

        fn event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
            match event {
                Event::Said(text) => self.say(text),
                Event::Picked(number, _, _) if number != self.opening => {
                    self.say(format!("réponse en retard du sélecteur n°{number} : ignorée"));
                }
                Event::Picked(number, _, Err(error)) => {
                    self.say(format!("sélecteur n°{number} : {error} ; rien ne change"));
                }
                Event::Picked(number, at, Ok(picked)) => self.preview(number, at, picked, window, cx),
            }
            cx.notify();
        }

        /// Opens the chosen source beside the one that is shared.
        fn preview(
            &mut self,
            number: u64,
            at: Instant,
            picked: PickedShare,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let name = format!("n°{number} ({:?})", picked.video.kind());
            let mut screen = picked.video;
            let (sink, frames, ended) = probe_queue();
            let (latest, feed) = watch::channel(None);
            let (counted, images) = watch::channel((0u64, None));
            let events = self.events.clone();
            let label = name.clone();
            std::thread::spawn(move || {
                let mut first = true;
                loop {
                    match frames.recv_timeout(Duration::from_millis(200)) {
                        Ok(frame) => {
                            if std::mem::take(&mut first) {
                                let (w, h) = (frame.size().width(), frame.size().height());
                                let _ = events.send(Event::Said(format!(
                                    "source {label} : première image {w}x{h}, {} ms après le choix",
                                    at.elapsed().as_millis()
                                )));
                            }
                            counted.send_modify(|c| *c = (c.0 + 1, Some(Instant::now())));
                            latest.send_replace(Some(Arc::new(frame)));
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => break,
                    }
                    if *ended.borrow() {
                        let _ = events.send(Event::Said(format!(
                            "source {label} : arrêtée par le système (fenêtre fermée, « Arrêter le partage »)"
                        )));
                        break;
                    }
                }
            });
            let request = CaptureRequest {
                max_size: FrameSize::QUAD_HD,
                frame_rate: 30,
            };
            // On the main thread here, to keep the program short; the client
            // must not do that.
            let begin = Instant::now();
            match screen.start(request, sink) {
                Ok(()) => {
                    self.say(format!(
                        "source {name} : capture ouverte en {} ms ; autorisation « Enregistrement de l'écran » : {}",
                        begin.elapsed().as_millis(),
                        permission()
                    ));
                    let running = Running {
                        _screen: screen,
                        name,
                        feed: feed.clone(),
                        images,
                    };
                    let live = cx.new(|cx| Live::new(feed, window, cx));
                    self.preview = Some((running, live));
                }
                Err(error) => self.say(format!("source {name} : {error}")),
            }
        }

        /// "Partager": the preview takes the place of the share.
        fn share(&mut self) {
            let Some(next) = self.preview.take() else {
                return self.say("rien à partager");
            };
            let last = self.shared.as_ref().and_then(|(running, _)| running.images.borrow().1);
            let name = next.0.name.clone();
            let has_image = next.0.feed.borrow().is_some();
            let begin = Instant::now();
            let previous = self.shared.replace(next);
            drop(previous);
            self.say(format!(
                "partage : {name} (image déjà là : {has_image}) ; dernière image de l'ancienne source il y a {:?} ; ancienne capture fermée en {} ms",
                last.map(|at| at.elapsed()),
                begin.elapsed().as_millis()
            ));
        }
    }

    fn permission() -> &'static str {
        // Reads the state, never asks.
        if objc2_core_graphics::CGPreflightScreenCaptureAccess() {
            "ACCORDÉE (essai sans valeur : la retirer d'abord)"
        } else {
            "absente (normal)"
        }
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let pane = |title: &str, content: &Option<(Running, Entity<Live>)>| {
                let state = content.as_ref().map_or("aucune source".into(), |(running, _)| {
                    let (count, last) = *running.images.borrow();
                    format!(
                        "{} : {count} images, dernière il y a {:.1} s",
                        running.name,
                        last.map_or(0.0, |at| at.elapsed().as_secs_f64())
                    )
                });
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .child(format!("{title} — {state}"))
                    .child(div().flex_1().children(content.as_ref().map(|(_, live)| live.clone())))
            };
            div()
                .flex()
                .flex_col()
                .size_full()
                .gap(px(8.))
                .p(px(10.))
                .bg(rgb(0x202028))
                .text_color(rgb(0xffffff))
                .text_size(px(13.))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(button("1. Choisir un écran", cx.listener(|p, _, _, _| p.choose(false))))
                        .child(button("2. Choisir une fenêtre", cx.listener(|p, _, _, _| p.choose(true))))
                        .child(button("3. Partager", cx.listener(|p, _, _, _| p.share())))
                        .child(button("4. Fermer l'aperçu", cx.listener(|p, _, _, _| {
                            p.opening += 1;
                            p.preview = None;
                            p.say("aperçu fermé ; un choix encore à venir sera ignoré");
                        })))
                        .child(button("5. Arrêter le partage", cx.listener(|p, _, _, _| {
                            p.shared = None;
                            p.say("partage arrêté");
                        }))),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .gap(px(8.))
                        .child(pane("PARTAGE", &self.shared))
                        .child(pane("APERÇU", &self.preview)),
                )
                .child(format!(
                    "« Enregistrement de l'écran » : {} (au départ : {})",
                    permission(),
                    if self.permission_at_start { "accordée" } else { "absente" }
                ))
                .children(self.lines.iter().cloned().map(|line| div().text_size(px(11.)).child(line)))
        }
    }

    pub fn main() {
        tracing_subscriber::fmt().init();
        Application::new().run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1100.), px(760.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            };
            cx.open_window(options, |window, cx| {
                let (events, mut received) = mpsc::unbounded_channel();
                let probe = cx.new(|_| Probe {
                    events,
                    opening: 0,
                    preview: None,
                    shared: None,
                    lines: VecDeque::new(),
                    start: Instant::now(),
                    permission_at_start: objc2_core_graphics::CGPreflightScreenCaptureAccess(),
                });
                let target = probe.downgrade();
                window
                    .spawn(cx, async move |cx| {
                        while let Some(event) = received.recv().await {
                            let done = target.update_in(cx, |p, window, cx| p.event(event, window, cx));
                            if done.is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                // Counters refreshed twice a second.
                let target = probe.downgrade();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(500)).await;
                        if target.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                probe
            })
            .expect("window");
            cx.activate(true);
        });
    }
}
