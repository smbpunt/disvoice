//! Image of a watched video (T18, T31), in its own GPUI entity:
//! a new frame only redraws it, not the chat or the channel
//! list. Only the last frame counts: the engine stream ([`VideoFeed`])
//! overwrites those the display did not take. Wherever it is drawn, it
//! reports its width to the model, which chooses the version (F468).
//!
//! macOS: the image arrives in a buffer of the system, filled by the
//! decoding thread, which goes as is to Metal (`gpui::surface`).
//! Elsewhere, or with `DISVOICE_VIDEO_IMAGE=1` on macOS: conversion to
//! BGRA off the interface thread, then `RenderImage`; the previous image
//! is removed from the atlas on each new one (`drop_image`), otherwise the
//! memory would grow with every frame.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    DrawnSize, Intent, VideoFeed, VideoId, VideoIntent, ViewerFeed, ViewerView, WatchedVideos,
};
use disvoice_client_core::i18n::{Lang, ViewerLabel};
#[cfg(target_os = "macos")]
use disvoice_client_core::media::DisplayBuffer;
use disvoice_client_core::media::{Picture, VideoFrame};
#[cfg(target_os = "macos")]
use disvoice_platform::share::video_surface;
use gpui::{
    AnyElement, AppContext as _, Context, Div, Entity, IntoElement, ObjectFit, ParentElement as _,
    Render, RenderImage, Styled as _, StyledImage as _, Task, Window, canvas, div, img,
};
use image::{Frame, RgbaImage};

use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::{self, Theme};

/// Environment variable that forces image display on macOS.
const FORCE_IMAGE: &str = "DISVOICE_VIDEO_IMAGE";

/// Are the images to be drawn as anywhere else, without the buffers of the
/// system?
pub(crate) fn plain_pictures() -> bool {
    std::env::var_os(FORCE_IMAGE).is_some()
}

/// Image ready to draw.
enum Shown {
    /// Buffer of the system drawn by Metal, held as long as it is on screen:
    /// it is not filled again meanwhile.
    #[cfg(target_os = "macos")]
    Surface(Arc<dyn DisplayBuffer>),
    /// BGRA image in the window atlas.
    Image(Arc<RenderImage>),
}

/// The watched videos, for the places that draw them.
#[derive(Clone)]
pub(crate) struct Videos {
    /// Images of each, from the engine.
    pub(crate) feeds: WatchedVideos,
    /// The one of the launcher, seen by the user alone (F480).
    pub(crate) preview: WatchedVideos,
    /// My own share and my webcam, taken here (F459, F480).
    pub(crate) own: WatchedVideos,
    pub(crate) intents: Intents,
}

/// Last image of a watched video.
pub(crate) struct VideoSurface {
    video: VideoId,
    picture: Option<Shown>,
    intents: Intents,
    /// Size at which the model believes this video is drawn, or the one just
    /// reported to it; `None` for my own images, of which there is a single
    /// version: the preview of the launcher, my share in the call.
    drawn: Option<Rc<Cell<Option<DrawnSize>>>>,
    /// Language of the wait for the first frame (F187).
    lang: Lang,
    /// Received in less than what is displayed, the connection being too slow
    /// (F487).
    slow: bool,
    /// At the place of a photo, or over a share: what is under it stays in
    /// sight until the first frame (F478, F482).
    seated: bool,
    _feed: Task<()>,
}

impl VideoSurface {
    /// Follows the images of a video in this window.
    pub(crate) fn new(
        viewer: &ViewerView,
        videos: &Videos,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Nothing is asked of the server for mine: its size does not matter.
        let (images, drawn) = match viewer.feed {
            ViewerFeed::Received => (&videos.feeds, Some(Rc::new(Cell::new(viewer.drawn)))),
            ViewerFeed::Own => (&videos.own, None),
        };
        let feed = VideoFeed::new(images.clone(), viewer.video);
        Self {
            video: viewer.video,
            picture: None,
            intents: videos.intents.clone(),
            drawn,
            lang: viewer.lang,
            slow: viewer.slow,
            seated: viewer.seated(),
            _feed: Self::draw_each(feed, window, cx),
        }
    }

    /// Follows the images of the launcher's preview.
    pub(crate) fn preview(
        (video, lang): (VideoId, Lang),
        videos: &Videos,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let feed = VideoFeed::new(videos.preview.clone(), video);
        Self {
            video,
            picture: None,
            intents: videos.intents.clone(),
            drawn: None,
            lang,
            slow: false,
            seated: false,
            _feed: Self::draw_each(feed, window, cx),
        }
    }

    /// Shows each image of `feed` as it comes.
    fn draw_each(mut feed: VideoFeed, window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(picture) = feed.next().await {
                let picture = match picture {
                    Some(Picture::Frame(frame)) => {
                        let converted = cx.background_spawn(async move { to_image(&frame) });
                        Some(Shown::Image(converted.await))
                    }
                    #[cfg(target_os = "macos")]
                    Some(Picture::Ready(buffer)) => Some(Shown::Surface(buffer)),
                    // No system buffer elsewhere (`SystemShare`).
                    #[cfg(not(target_os = "macos"))]
                    Some(Picture::Ready(_)) => None,
                    None => None,
                };
                let shown = this.update_in(cx, |this, window, cx| this.show(picture, window, cx));
                if shown.is_err() {
                    break;
                }
            }
        })
    }

    /// New state of the same video: displayed language, size known, mark,
    /// place.
    pub(crate) fn follow(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        if let Some(drawn) = &self.drawn {
            drawn.set(viewer.drawn);
        }
        let shown = (viewer.lang, viewer.slow, viewer.seated());
        if shown != (self.lang, self.slow, self.seated) {
            (self.lang, self.slow, self.seated) = shown;
            cx.notify();
        }
    }

    /// Tells the model, at each drawing, when the width crosses a threshold.
    fn width_report(&self) -> Option<impl IntoElement + use<>> {
        let (video, drawn) = (self.video, Rc::clone(self.drawn.as_ref()?));
        let intents = self.intents.clone();
        let report = canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width) * window.scale_factor();
                if let Some(size) = DrawnSize::crossed(drawn.get(), width) {
                    drawn.set(Some(size));
                    intents.send(Intent::Video(VideoIntent::Drawn(video, size)));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        Some(report)
    }

    /// Replaces the displayed image; the old one leaves the atlas.
    fn show(&mut self, next: Option<Shown>, window: &mut Window, cx: &mut Context<Self>) {
        self.replace(next, window);
        #[cfg(feature = "measure")]
        crate::measure::proto::COUNTS
            .shown
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        cx.notify();
    }

    /// Size of the image displayed, in pixels.
    pub(crate) fn picture_size(&self) -> Option<(u32, u32)> {
        match self.picture.as_ref()? {
            #[cfg(target_os = "macos")]
            Shown::Surface(buffer) => {
                let size = buffer.size();
                Some((size.width(), size.height()))
            }
            Shown::Image(image) => {
                let size = image.size(0);
                Some((size.width.into(), size.height.into()))
            }
        }
    }

    /// Removes the image from the atlas before the entity disappears.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.replace(None, window);
    }

    fn replace(&mut self, next: Option<Shown>, window: &mut Window) {
        if let Some(Shown::Image(old)) = std::mem::replace(&mut self.picture, next)
            && let Err(error) = window.drop_image(old)
        {
            tracing::debug!("image already removed: {error}");
        }
    }
}

/// Shows a video at a location (`shown`), or removes it (`None`): the surface
/// is created when the video arrives and removed from the atlas when it leaves
/// or gives its place to another. Nothing is decoded here.
pub(crate) fn show_video<T>(
    slot: &mut Option<Entity<VideoSurface>>,
    shown: Option<&ViewerView>,
    videos: &Videos,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    if let Some(surface) = slot.take() {
        match shown.filter(|viewer| viewer.video == surface.read(cx).video) {
            Some(viewer) => {
                surface.update(cx, |surface, cx| surface.follow(viewer, cx));
                *slot = Some(surface);
                return;
            }
            None => surface.update(cx, |surface, _| surface.release(window)),
        }
    }
    *slot = shown.map(|viewer| cx.new(|cx| VideoSurface::new(viewer, videos, window, cx)));
}

/// Conversion to BGRA, the byte order that `RenderImage` expects.
fn to_image(frame: &VideoFrame) -> Arc<RenderImage> {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    let size = frame.size();
    let image = RgbaImage::from_raw(size.width(), size.height(), bgra)
        .unwrap_or_else(|| RgbaImage::new(size.width(), size.height()));
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// "Connexion lente" (F487), wherever the video is shown; smaller at the place
/// of a photo (`seated`).
fn slow_mark(lang: Lang, seated: bool, t: &Theme) -> Div {
    let (padding, text) = if seated {
        (t.space.xs, t.text.xs)
    } else {
        (t.space.md, t.text.sm)
    };
    div()
        .absolute()
        .left(t.space.xs)
        .bottom(t.space.xs)
        .px(padding)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .bg(t.color.raised)
        .text_size(text)
        .text_color(t.color.pending_ink)
        .child(ViewerLabel::SlowConnection.text(lang))
}

impl Render for VideoSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let content: AnyElement = match &self.picture {
            #[cfg(target_os = "macos")]
            Some(Shown::Surface(buffer)) => video_surface(buffer.as_ref()).map_or_else(
                || div().into_any_element(),
                |pixels| {
                    gpui::surface(pixels)
                        .object_fit(ObjectFit::Contain)
                        .size_full()
                        .into_any_element()
                },
            ),
            Some(Shown::Image(image)) => img(Arc::clone(image))
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            // What is under it says so (`super::webcam`, `super::bubble`).
            None if self.seated => div().into_any_element(),
            None => caption(ViewerLabel::WaitingForImage.text(self.lang), &t)
                .text_color(t.color.on_video)
                .into_any_element(),
        };
        let see_through = self.seated && self.picture.is_none();
        let ground = if see_through {
            t.color.transparent
        } else {
            t.color.video
        };
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .bg(ground)
            .child(content)
            .children(self.slow.then(|| slow_mark(self.lang, self.seated, &t)))
            .children(self.width_report())
    }
}
