//! Streamed GIF (option measured outside the listed fallbacks): a thread
//! decodes one frame ahead (bounded channel of 1), the view keeps only
//! the frame on screen and removes the previous one from the atlas, as
//! `views/video.rs` already does for a watched share. The player stops and
//! releases its frame when it is no longer rendered (scrolled out).

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, ParentElement as _, Render, RenderImage, Styled as _, Task, Window, div,
    img, prelude::FluentBuilder as _, px,
};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder as _, Frame};

pub struct GifPlayer {
    path: PathBuf,
    w: f32,
    h: f32,
    current: Option<Arc<RenderImage>>,
    running: bool,
    last_render: Instant,
    _task: Option<Task<()>>,
}

impl GifPlayer {
    pub fn new(path: PathBuf, w: f32, h: f32) -> Self {
        Self {
            path,
            w,
            h,
            current: None,
            running: false,
            last_render: Instant::now(),
            _task: None,
        }
    }

    pub fn has_frame(&self) -> bool {
        self.current.is_some()
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.running = true;
        let rx = spawn_decoder(self.path.clone());
        self._task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut rx: Receiver<Frame> = rx;
            loop {
                let (back, frame) = cx
                    .background_executor()
                    .spawn(async move {
                        let f = rx.recv().ok();
                        (rx, f)
                    })
                    .await;
                rx = back;
                let Some(frame) = frame else { break };
                let delay: Duration = frame.delay().into();
                let image = Arc::new(RenderImage::new([frame]));
                let go_on = this
                    .update_in(cx, |p, window, cx| {
                        if p.last_render.elapsed() > Duration::from_millis(250) {
                            if let Some(old) = p.current.take() {
                                let _ = window.drop_image(old);
                            }
                            p.running = false;
                            cx.notify();
                            return false;
                        }
                        if let Some(old) = p.current.replace(image) {
                            let _ = window.drop_image(old);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
                cx.background_executor().timer(delay).await;
            }
        }));
    }
}

fn spawn_decoder(path: PathBuf) -> Receiver<Frame> {
    let (tx, rx) = sync_channel::<Frame>(1);
    std::thread::spawn(move || {
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        loop {
            let Ok(decoder) = GifDecoder::new(Cursor::new(bytes.as_slice())) else {
                return;
            };
            for frame in decoder.into_frames() {
                let Ok(mut frame) = frame else { return };
                for p in frame.buffer_mut().chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                if tx.send(frame).is_err() {
                    return;
                }
            }
        }
    });
    rx
}

impl Render for GifPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.last_render = Instant::now();
        if !self.running {
            self.start(window, cx);
        }
        div()
            .w(px(self.w))
            .h(px(self.h))
            .when_some(self.current.clone(), |d, image| {
                d.child(img(image).size_full())
            })
    }
}
