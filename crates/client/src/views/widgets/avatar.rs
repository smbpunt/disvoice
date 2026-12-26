//! The one avatar of a person (F160, F300): their picture when the view
//! names one, otherwise their initials on their tint, with or without the
//! badge of their status (F285). Which picture, if any, is decided by
//! `client-core`; here it is only drawn, through the window's picture
//! cache, decoded at twice its diameter (T100) and cut round. The
//! initials are always drawn underneath and the picture over them: they
//! show while it is decoded, each time it comes back into view, and when
//! it cannot be decoded (F300).

use disvoice_client_core::app::{Monogram, PhotoKey, Status, photo_side};
use gpui::{
    Div, Entity, FontWeight, ImageSource, ObjectFit, ParentElement as _, Pixels, Resource,
    SharedString, Styled as _, StyledImage as _, div, img,
};

use super::status_badge;
use crate::theme::{Theme, TintColors};
use crate::views::attachments::PictureCache;

/// What an avatar shows: initials, and the picture that replaces them
/// once it is in memory.
#[derive(Clone, Copy)]
pub(crate) struct Face<'a> {
    pub(crate) monogram: &'a Monogram,
    pub(crate) photo: Option<&'a PhotoKey>,
}

impl<'a> Face<'a> {
    pub(crate) fn new(monogram: &'a Monogram, photo: Option<&'a PhotoKey>) -> Self {
        Self { monogram, photo }
    }
}

/// Size of an avatar: its diameter and the size of its initials.
#[derive(Clone, Copy)]
pub(crate) struct AvatarSize {
    pub(crate) diameter: Pixels,
    pub(crate) text: Pixels,
}

impl AvatarSize {
    pub(crate) fn new(diameter: Pixels, text: Pixels) -> Self {
        Self { diameter, text }
    }
}

/// Key of a picture decoded for a circle of `diameter`: one image per
/// member and per size (T100).
pub(super) fn sized_key(photo: &PhotoKey, diameter: Pixels) -> SharedString {
    let side = photo_side(f32::from(diameter));
    SharedString::from(format!("{}@{side}", photo.as_str()))
}

/// Is `photo`, drawn in a circle of `diameter`, ready to be painted? For
/// the measures.
#[cfg(any(feature = "measure", all(test, target_os = "macos")))]
pub(crate) fn photo_ready(
    cache: &PictureCache,
    photo: &PhotoKey,
    diameter: Pixels,
    cx: &gpui::App,
) -> bool {
    cache.is_ready(&sized_key(photo, diameter), cx)
}

/// Round avatar of a person: their picture, or their initials.
pub(crate) fn avatar(
    face: Face<'_>,
    size: AvatarSize,
    pictures: &Entity<PictureCache>,
    t: &Theme,
) -> Div {
    let tint = t.color.tint(face.monogram.tint);
    let weight = t.weight.semibold;
    let under = initials(face.monogram, size, tint, weight);
    let Some(photo) = face.photo else {
        return under;
    };
    let key = sized_key(photo, size.diameter);
    let picture = img(ImageSource::Resource(Resource::Embedded(key)))
        .image_cache(pictures)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded_full()
        .object_fit(ObjectFit::Cover);
    under.relative().child(picture)
}

/// Avatar with the badge of a status at the bottom right: online members
/// (F285), my avatar of the top bar (R2), the member card.
pub(crate) fn status_avatar(
    face: Face<'_>,
    status: Status,
    size: AvatarSize,
    pictures: &Entity<PictureCache>,
    t: &Theme,
) -> Div {
    div()
        .relative()
        .flex_none()
        .child(avatar(face, size, pictures, t))
        .child(status_badge(status, t).absolute().right_0().bottom_0())
}

/// Initials on their tint.
fn initials(monogram: &Monogram, size: AvatarSize, tint: TintColors, weight: FontWeight) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size.diameter)
        .rounded_full()
        .bg(tint.fill)
        .text_color(tint.ink)
        .text_size(size.text)
        .font_weight(weight)
        .child(SharedString::from(monogram.initials.clone()))
}
