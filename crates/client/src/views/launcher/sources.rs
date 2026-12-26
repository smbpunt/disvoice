//! Sources of the launcher: thumbnails of the screens and windows (F450 to
//! F452), names of the cameras (F453).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use disvoice_client_core::app::{LauncherView, SourceTileView};
use disvoice_client_core::media::{SourceImage, SourcePicture};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderImage,
    SharedString, Size, StatefulInteractiveElement as _, Styled as _, Window, div, img,
};
use image::{Frame, RgbaImage};

use super::note;
use crate::views::Ctx;
use crate::views::widgets::{captioned, one_line};

/// Pictures of the sources shown, in the atlas of the window: each leaves it
/// when another replaces it, or with its source.
#[derive(Default)]
pub(crate) struct Thumbnails(RefCell<HashMap<String, Drawn>>);

/// A thumbnail, and the image it was made into.
type Drawn = (Arc<SourcePicture>, Arc<RenderImage>);

impl Thumbnails {
    /// Keeps the pictures of the launcher as it is now, and no other.
    pub(crate) fn follow(&self, launcher: Option<&LauncherView>, window: &mut Window) {
        let tiles = launcher.map_or(&[][..], LauncherView::tiles);
        let held = |id: &String, picture: &Arc<SourcePicture>| {
            let mut tiles = tiles.iter().filter(|tile| tile.id == *id);
            tiles.any(|tile| {
                let now = tile.picture.as_ref();
                now.is_some_and(|now| Arc::ptr_eq(now, picture))
            })
        };
        let gone = |id: &String, shown: &mut (Arc<SourcePicture>, _)| !held(id, &shown.0);
        let mut kept = self.0.borrow_mut();
        for (_, (_, image)) in kept.extract_if(gone) {
            if let Err(error) = window.drop_image(image) {
                tracing::debug!("thumbnail already removed: {error}");
            }
        }
        for tile in tiles {
            if let Some(picture) = &tile.picture
                && !kept.contains_key(&tile.id)
                && let Some(image) = to_image(picture)
            {
                let shown = (Arc::clone(picture), image);
                kept.insert(tile.id.clone(), shown);
            }
        }
    }

    fn get(&self, tile: &SourceTileView) -> Option<Arc<RenderImage>> {
        let kept = self.0.borrow();
        kept.get(&tile.id).map(|(_, image)| Arc::clone(image))
    }
}

/// The pixels are already in the order that `RenderImage` expects.
fn to_image(picture: &SourcePicture) -> Option<Arc<RenderImage>> {
    let image: &SourceImage = match picture {
        SourcePicture::Thumbnail(image) | SourcePicture::Icon(image) => image,
        SourcePicture::Missing => return None,
    };
    let pixels = image.bgra().to_vec();
    let image = RgbaImage::from_raw(image.width(), image.height(), pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// The sources of the tab, in rows that scroll; what the access to the camera
/// has to say comes first.
pub(super) fn render(notice: Option<&String>, tiles: &[SourceTileView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .children(notice.map(|text| note(text, t).flex_none().whitespace_normal()))
        .child(
            div()
                .id("launcher-sources")
                .flex()
                .flex_wrap()
                .content_start()
                .flex_1()
                .min_h_0()
                .gap(t.space.md)
                .overflow_y_scroll()
                .children(tiles.iter().map(|view| tile(view, ctx))),
        )
}

/// A click puts the source in the preview; it never shares it (F450).
fn tile(view: &SourceTileView, ctx: &Ctx) -> impl IntoElement + use<> {
    let t = ctx.theme;
    let hover = t.color.hover;
    let border = if view.chosen {
        t.color.accent
    } else {
        t.color.border
    };
    let name = SharedString::from(view.name.clone());
    let detail = view.detail.clone();
    div()
        .id(SharedString::from(view.id.clone()))
        .flex()
        .flex_col()
        .flex_none()
        .w(t.launcher.thumbnail.0 + (t.space.xs + t.size.border_thick) * 2.)
        .gap(t.space.xs)
        .p(t.space.xs)
        .rounded(t.radius.md)
        .border(t.size.border_thick)
        .border_color(border)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .when(view.drawable, |tile| tile.child(thumbnail(view, ctx)))
        .child(one_line(name).text_size(t.text.sm))
        .children(detail.map(|detail| captioned(one_line(detail), t)))
        .on_click(ctx.intents.on_click(view.intent.clone()))
}

/// Room of the picture, empty until it is drawn.
fn thumbnail(view: &SourceTileView, ctx: &Ctx) -> Div {
    let room = ctx.theme.launcher.thumbnail;
    let picture = ctx.thumbnails.get(view).map(|image| {
        let pixels = image.size(0).map(|side| Pixels::from(u32::from(side)));
        let (width, height) = fitted(pixels, room);
        img(Arc::clone(&image)).w(width).h(height)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(room.0)
        .h(room.1)
        .overflow_hidden()
        .bg(ctx.theme.color.field)
        .children(picture)
}

/// Size of a picture whole in its room, a small one (icon) as it is. Given to
/// GPUI as such: left to a fit, the picture takes its height from its width and
/// leaves its room.
fn fitted(picture: Size<Pixels>, room: (Pixels, Pixels)) -> (Pixels, Pixels) {
    let scale = (room.0 / picture.width)
        .min(room.1 / picture.height)
        .min(1.);
    (picture.width * scale, picture.height * scale)
}

#[cfg(test)]
mod tests {
    use gpui::{px, size};

    use super::*;

    /// F451, F452: whole and in proportion, whatever its shape; an icon is not
    /// enlarged.
    #[test]
    fn a_picture_keeps_its_proportions_in_its_room() {
        let shown = |width, height| fitted(size(px(width), px(height)), (px(160.), px(90.)));
        assert_eq!(shown(480., 270.), (px(160.), px(90.)));
        assert_eq!(shown(135., 270.), (px(45.), px(90.)));
        assert_eq!(shown(480., 90.), (px(160.), px(30.)));
        assert_eq!(shown(32., 32.), (px(32.), px(32.)));
    }
}
