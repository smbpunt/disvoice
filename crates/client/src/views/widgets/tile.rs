//! The one tile of a server (F160, F363): a rounded square with its
//! initials on its tint and, when the view names one, its picture over
//! them, through the window's picture cache. Every place that shows a
//! server draws it here: home cards, the calm home, "Your servers" and
//! the header of the channel panel. Which picture, if any, is decided by
//! `client-core` (none while the pictures are hidden, F364).

use gpui::{
    Div, Entity, ImageSource, ObjectFit, ParentElement as _, Resource, SharedString, Styled as _,
    StyledImage as _, div, img,
};

use super::avatar::{AvatarSize, Face, sized_key};
use crate::theme::Theme;
use crate::views::attachments::PictureCache;

/// Tile of a server: its picture over its initials.
pub(crate) fn server_tile(
    face: Face<'_>,
    size: AvatarSize,
    pictures: &Entity<PictureCache>,
    t: &Theme,
) -> Div {
    let tint = t.color.tint(face.monogram.tint);
    let under = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size.diameter)
        .rounded(t.radius.xl)
        .bg(tint.fill)
        .text_color(tint.ink)
        .text_size(size.text)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(face.monogram.initials.clone()));
    let Some(photo) = face.photo else {
        return under;
    };
    let picture = img(ImageSource::Resource(Resource::Embedded(sized_key(
        photo,
        size.diameter,
    ))))
    .image_cache(pictures)
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .rounded(t.radius.xl)
    .object_fit(ObjectFit::Cover);
    under.relative().child(picture)
}

/// Size of the usual tile of a server.
pub(crate) fn tile_size(t: &Theme) -> AvatarSize {
    AvatarSize::new(t.size.tile, t.text.lg)
}
