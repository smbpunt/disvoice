//! T165 (h): cameras. By hand: it switches a camera on.
//!
//! `--list` prints the devices, the access and the formats, and opens
//! nothing: no light, no question from the system.
//!
//! In the window: "Ouvrir" next to each camera, "Fermer", "Réglages". The
//! terminal gives the delay to the first image and the closing time.

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use clap::Parser;
use disvoice_client_core::media::{ColorRange, FrameSize, VideoFrame};
use gpui::{
    App, AppContext as _, Application, Bounds, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Window, WindowBounds, WindowOptions, div, px, rgb, size,
};
use proto_t165::view::{Live, button};
use proto_t165_sys::camera::{self, Access, Camera, CameraEvent, CameraInfo, Nv12};
use tokio::sync::watch;

#[derive(Parser)]
struct Args {
    /// Lists, opens nothing.
    #[arg(long)]
    list: bool,
    #[arg(long, default_value_t = 1280)]
    width: u32,
    #[arg(long, default_value_t = 720)]
    height: u32,
    #[arg(long, default_value_t = 30.0)]
    fps: f64,
}

fn print_list(cameras: &Result<Vec<CameraInfo>, String>) {
    println!("accès : {:?}", camera::access());
    match cameras {
        Err(error) => println!("liste refusée : {error}"),
        Ok(cameras) => {
            for info in cameras {
                println!("{} — état : {}\n  id {}", info.name, camera::state(&info.id), info.id);
                for f in &info.formats {
                    println!(
                        "  {}x{} {} jusqu'à {:.0} images/s",
                        f.width,
                        f.height,
                        camera::code(f.code),
                        f.max_fps
                    );
                }
            }
            println!("{} caméra(s)", cameras.len());
        }
    }
}

fn frame(image: Nv12) -> Option<Arc<VideoFrame>> {
    let size = FrameSize::new(image.width, image.height).ok()?;
    let range = if image.full_range { ColorRange::Full } else { ColorRange::Limited };
    VideoFrame::new(size, range, Duration::ZERO, image.data)
        .ok()
        .map(Arc::new)
}

struct Page {
    args: Args,
    cameras: Result<Vec<CameraInfo>, String>,
    open: Option<Camera>,
    said: String,
    images: watch::Sender<Option<Arc<VideoFrame>>>,
    live: Entity<Live>,
}

impl Page {
    fn say(&mut self, words: String, cx: &mut Context<Self>) {
        println!("{words}");
        self.said = words;
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        let Some(camera) = self.open.take() else {
            return;
        };
        let start = Instant::now();
        drop(camera);
        self.images.send_replace(None);
        let took = start.elapsed().as_millis();
        self.say(
            format!("caméra fermée en {took} ms : le voyant doit s'éteindre maintenant"),
            cx,
        );
    }

    fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.close(cx);
        match camera::access() {
            Access::Denied => {
                return self.say("accès refusé : bouton Réglages".into(), cx);
            }
            Access::Unasked => {
                self.say("question posée par le système ; répondre, puis Ouvrir à nouveau".into(), cx);
                camera::ask(|yes| println!("réponse du système : {yes}"));
                return;
            }
            Access::Granted | Access::Unknown => {}
        }
        println!("état avant l'ouverture : {}", camera::state(&id));
        let (wanted, fps) = ((self.args.width, self.args.height), self.args.fps);
        let (out, events) = channel();
        let start = Instant::now();
        let images = self.images.clone();
        // The opening waits for the device: never on the interface thread.
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { Camera::open(&id, wanted, fps, out) })
                .await;
            std::thread::spawn(move || watch_events(start, &events, &images));
            let _ = this.update(cx, |this, cx| match opened {
                Ok((camera, words)) => {
                    this.open = Some(camera);
                    let took = start.elapsed().as_millis();
                    this.say(format!("ouverte en {took} ms ; {words}"), cx);
                }
                Err(error) => this.say(format!("ouverture refusée : {error}"), cx),
            });
        })
        .detach();
    }
}

/// Ends with the camera, which drops the other side.
fn watch_events(
    start: Instant,
    events: &std::sync::mpsc::Receiver<CameraEvent>,
    images: &watch::Sender<Option<Arc<VideoFrame>>>,
) {
    let (mut count, mut since) = (0u32, Instant::now());
    let mut first = true;
    for event in events {
        match event {
            CameraEvent::Lost(why) => println!("caméra perdue : {why}"),
            CameraEvent::Image(image) => {
                if std::mem::take(&mut first) {
                    println!(
                        "PREMIÈRE IMAGE en {} ms, {}x{}, plage {} (attendu : moins de 2 000 ms)",
                        start.elapsed().as_millis(),
                        image.width,
                        image.height,
                        if image.full_range { "complète" } else { "limitée" }
                    );
                }
                count += 1;
                if since.elapsed() >= Duration::from_secs(5) {
                    println!("{:.1} images/s", f64::from(count) / since.elapsed().as_secs_f64());
                    (count, since) = (0, Instant::now());
                }
                images.send_replace(frame(image));
            }
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().gap(px(8.)).p(px(8.));
        for info in self.cameras.iter().flatten() {
            let (id, page) = (info.id.clone(), cx.entity());
            row = row.child(button(format!("Ouvrir {}", info.name), move |_, _, cx| {
                page.update(cx, |page, cx| page.open(id.clone(), cx));
            }));
        }
        let (closing, listing) = (cx.entity(), cx.entity());
        row = row
            .child(button("Fermer", move |_, _, cx| {
                closing.update(cx, |page, cx| page.close(cx));
            }))
            .child(button("Relire la liste", move |_, _, cx| {
                listing.update(cx, |page, cx| {
                    page.cameras = camera::list();
                    print_list(&page.cameras);
                    cx.notify();
                });
            }))
            .child(button("Réglages", |_, _, _| camera::open_settings()));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x1e1f22))
            .text_color(rgb(0xffffff))
            .child(row)
            .child(div().p(px(8.)).child(self.said.clone()))
            .child(div().flex_1().min_h(px(0.)).child(self.live.clone()))
    }
}

fn main() {
    let args = Args::parse();
    let cameras = camera::list();
    print_list(&cameras);
    if args.list {
        return;
    }
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.), px(640.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        cx.open_window(options, move |window, cx| {
            window.set_window_title("Prototype T165 (h) : caméra");
            let (images, feed) = watch::channel(None);
            let live = cx.new(|cx| Live::new(feed, window, cx));
            cx.new(|_| Page {
                args,
                cameras,
                open: None,
                said: "Aucune caméra ouverte : le voyant doit être éteint".into(),
                images,
                live,
            })
        })
        .expect("window");
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.activate(true);
    });
}
