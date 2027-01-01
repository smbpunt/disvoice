//! Images of a theme previewed without being applied (F506): kept while the
//! preview is on screen.

use disvoice_client_core::app::ThemePreviewView;
use gpui::{Context, Window};

use super::images::{Picture, Prepared};
use super::picture::decode;
use super::{Backdrop, release};
use crate::theme::BackdropPaint;

impl Backdrop {
    /// Images of the theme previewed, if they are not already kept for the
    /// backdrop: computed and decoded in the same way, the former given back.
    pub(super) fn show_previewed(
        &mut self,
        previewed: Option<ThemePreviewView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (paint, picture) = previewed
            .map(|preview| (BackdropPaint::new(&preview.theme), preview.picture))
            .unzip();
        let paint = paint.filter(|paint| self.prepared.get(paint).is_none());
        let picture = picture
            .flatten()
            .filter(|picture| self.pictures.get(picture).is_none());
        let left = match paint {
            Some(paint) => {
                let known = self.previewed.get(&paint).is_some();
                let left = self.previewed.show(paint.clone(), |_| Prepared::default());
                if !known {
                    self.compute(paint, cx);
                }
                left
            }
            None => self.previewed.clear(),
        };
        let pictures = match picture {
            Some(picture) => self
                .previewed_pictures
                .show(picture, |picture| decode(picture.clone(), window, cx)),
            None => self.previewed_pictures.clear(),
        };
        if left.is_empty() && pictures.is_empty() {
            return;
        }
        let images = left.into_iter().flat_map(Prepared::into_images);
        let pictures = pictures.iter().filter_map(Picture::image).cloned();
        release(images.chain(pictures), window, cx);
        cx.notify();
    }

    /// Images of a theme, applied or previewed, to complete them.
    pub(super) fn images_mut(&mut self, paint: &BackdropPaint) -> Option<&mut Prepared> {
        let applied = self.prepared.get_mut(paint);
        applied.or_else(|| self.previewed.get_mut(paint))
    }
}
