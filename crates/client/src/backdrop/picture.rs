//! Background image of the applied theme (F502): decoded off the interface
//! thread, drawn, and its tones told to the theme (F617).

use std::sync::Arc;

use disvoice_client_core::app::{BackdropPicture, DisplayError, frame_tones};
use disvoice_theme::ImageTones;
use gpui::{Context, RenderImage, Window};
use image::Frame;

use super::images::Picture;
use super::{Backdrop, release};
use crate::theme;

/// An image and its tones; `None` for one without pixels.
type Decoded = (Frame, Option<ImageTones>);

impl Backdrop {
    /// Background image given by the model, already prepared (F502): decoded
    /// off the interface thread, the former given back at once.
    pub(super) fn show_picture(
        &mut self,
        picture: Option<BackdropPicture>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = match picture {
            Some(picture) => self
                .pictures
                .show(picture, |picture| decode(picture.clone(), window, cx)),
            None => self.pictures.clear(),
        };
        if !left.is_empty() {
            let images = left.iter().filter_map(Picture::image).cloned();
            release(images, window, cx);
            cx.notify();
        }
        self.tell_tones(cx);
    }

    /// The colors of the roles stay readable over the image that is drawn, and
    /// over the bare backdrop until it is (F617).
    fn tell_tones(&mut self, cx: &mut Context<Self>) {
        let picture = self.views.borrow().backdrop.picture.clone();
        let shown = picture.and_then(|picture| self.pictures.get(&picture)?.tones());
        theme::show_image(shown, cx);
    }
}

/// Decodes a background image off the interface thread.
pub(super) fn decode(
    picture: BackdropPicture,
    window: &Window,
    cx: &mut Context<Backdrop>,
) -> Picture {
    let task = cx.spawn_in(window, async move |this, cx| {
        let source = picture.clone();
        let decoded = cx.background_executor().spawn(async move {
            let frame = source.decode()?;
            let tones = frame_tones(&frame);
            Ok((frame, tones))
        });
        let decoded = decoded.await;
        let shown = this.update(cx, |this, cx| {
            let applied = this.pictures.get_mut(&picture);
            let slot = applied.or_else(|| this.previewed_pictures.get_mut(&picture));
            if let Some(slot) = slot {
                finish(slot, decoded);
                cx.notify();
            }
            this.tell_tones(cx);
        });
        if shown.is_err() {
            tracing::debug!("backdrop closed before its image was decoded");
        }
    });
    Picture::Decoding(task)
}

/// The image of `slot` has been decoded, or refused.
fn finish(slot: &mut Picture, decoded: Result<Decoded, DisplayError>) {
    let ready = match decoded {
        Ok((frame, tones)) => Picture::Ready(Arc::new(RenderImage::new([frame])), tones),
        Err(error) => {
            tracing::warn!("background image not shown: {error}");
            Picture::Refused
        }
    };
    if let Picture::Decoding(task) = std::mem::replace(slot, ready) {
        // The task that brings it: let it end by itself.
        task.detach();
    }
}
