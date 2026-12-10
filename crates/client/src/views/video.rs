//! Image of a watched share (T18, T31), in its own GPUI entity:
//! a new frame only redraws it, not the chat or the channel
//! list. Only the last frame counts: the engine stream
//! (`tokio::sync::watch`) overwrites those the display did not take.
//!
//! macOS: the NV12 image goes as is to Metal (`gpui::surface`).
//! Elsewhere, or with `DISVOICE_VIDEO_IMAGE=1` on macOS: conversion to
//! BGRA off the interface thread, then `RenderImage`; the previous image
//! is removed from the atlas on each new one (`drop_image`), otherwise the
//! memory would grow with every frame.

use std::sync::Arc;

use disvoice_client_core::app::VideoFeed;
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use disvoice_client_core::media::VideoFrame;
use gpui::{
    AnyElement, AppContext as _, Context, IntoElement, ObjectFit, ParentElement as _, Render,
    RenderImage, Styled as _, StyledImage as _, Task, Window, div, img,
};
use image::{Frame, RgbaImage};

use super::widgets::caption;
use crate::theme;

/// Environment variable that forces image display on macOS.
const FORCE_IMAGE: &str = "DISVOICE_VIDEO_IMAGE";

/// Image ready to draw.
enum Picture {
    /// NV12 buffer drawn by Metal.
    #[cfg(target_os = "macos")]
    Surface(disvoice_platform::share::CVPixelBuffer),
    /// BGRA image in the window atlas.
    Image(Arc<RenderImage>),
}

/// Last image of a watched share.
pub(crate) struct VideoSurface {
    picture: Option<Picture>,
    /// Language of the wait for the first frame (F187).
    lang: Lang,
    _feed: Task<()>,
}

impl VideoSurface {
    /// Follows the engine image stream in this window.
    pub(crate) fn new(
        feed: VideoFeed,
        lang: Lang,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let as_image = !cfg!(target_os = "macos") || std::env::var_os(FORCE_IMAGE).is_some();
        let task = cx.spawn_in(window, async move |this, cx| {
            let mut feed = feed;
            loop {
                let frame = feed.borrow_and_update().clone();
                let picture = match frame {
                    Some(frame) if as_image => {
                        let converted = cx.background_spawn(async move { to_image(&frame) });
                        Some(Prepared::Image(converted.await))
                    }
                    Some(frame) => Some(Prepared::Frame(frame)),
                    None => None,
                };
                let shown = this.update_in(cx, |this, window, cx| this.show(picture, window, cx));
                if shown.is_err() || feed.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            picture: None,
            lang,
            _feed: task,
        }
    }

    /// Displayed language, followed when it changes.
    pub(crate) fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        if lang != self.lang {
            self.lang = lang;
            cx.notify();
        }
    }

    /// Replaces the displayed image; the old one leaves the atlas.
    fn show(&mut self, prepared: Option<Prepared>, window: &mut Window, cx: &mut Context<Self>) {
        let next = prepared.and_then(|prepared| match prepared {
            Prepared::Image(image) => Some(Picture::Image(image)),
            Prepared::Frame(frame) => surface_of(&frame),
        });
        self.replace(next, window);
        cx.notify();
    }

    /// Removes the image from the atlas before the entity disappears.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.replace(None, window);
    }

    fn replace(&mut self, next: Option<Picture>, window: &mut Window) {
        if let Some(Picture::Image(old)) = std::mem::replace(&mut self.picture, next)
            && let Err(error) = window.drop_image(old)
        {
            tracing::debug!("share image already removed: {error}");
        }
    }
}

/// Image prepared off the interface thread, or raw image to copy into
/// a buffer (macOS: the buffer does not leave the interface thread).
enum Prepared {
    Image(Arc<RenderImage>),
    Frame(Arc<VideoFrame>),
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

#[cfg(target_os = "macos")]
fn surface_of(frame: &VideoFrame) -> Option<Picture> {
    match disvoice_platform::share::video_surface(frame) {
        Ok(buffer) => Some(Picture::Surface(buffer)),
        Err(error) => {
            tracing::warn!("share image not displayed: {error}");
            None
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn surface_of(frame: &VideoFrame) -> Option<Picture> {
    Some(Picture::Image(to_image(frame)))
}

impl Render for VideoSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let content: AnyElement = match &self.picture {
            #[cfg(target_os = "macos")]
            Some(Picture::Surface(buffer)) => gpui::surface(buffer.clone())
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            Some(Picture::Image(image)) => img(Arc::clone(image))
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            None => caption(ViewerLabel::WaitingForImage.text(self.lang), &t)
                .text_color(t.color.on_video)
                .into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .bg(t.color.video)
            .child(content)
    }
}
