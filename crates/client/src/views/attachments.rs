//! Files of a message (F240 to F243, F246): its images in a row that
//! wraps, each in the box the model reserved, then its other files as
//! cards (`card`). A GIF plays over its fixed thumbnail when the model
//! gives its animation: by itself, or only under the pointer (F241,
//! F273). Every image goes through the window's picture cache; nothing
//! here decodes. The image of a direct link (F386) is drawn here too, as
//! an attached image, and so are the bytes of a card's thumbnail offered
//! to the cache (`link_preview`).

pub(crate) mod cache;
mod card;
mod near;

use std::collections::HashMap;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppView, AttachmentsView, ChatView, DraftFileId, GifId, GifListBody, ImageViewerView,
    LinkPreviewView, MainView, MessageView, ModalView, PictureId, PictureMotion, PictureUse,
    PictureView, ThumbnailView, WholeView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, ImageSource, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Resource, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, div, img, px,
};

pub(crate) use cache::{PictureCache, Pictures};
use cache::{Source, SourceKind};
pub(crate) use card::bar;
use card::card;
pub(crate) use near::NearPictures;

use super::message::Painter;
use crate::theme::Theme;

/// Which picture of a file a cache key stands for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Part {
    /// Its thumbnail, in the thread.
    Thumbnail,
    /// The GIF playing under the pointer.
    Animation,
    /// The whole image, in the viewer.
    Whole,
}

/// Key of a picture in the cache: identifiers are each server's own, and
/// a file is told apart from a picture of a preview.
pub(crate) fn key(part: Part, server: ServerId, picture: &PictureId) -> SharedString {
    let part = match part {
        Part::Thumbnail => "thumbnail",
        Part::Animation => "animation",
        Part::Whole => "whole",
    };
    SharedString::from(format!(
        "disvoice-picture/{server}/{part}/{}",
        name(picture)
    ))
}

/// A picture of the thread in a key or an element id.
fn name(picture: &PictureId) -> String {
    match picture {
        PictureId::File(file) => file.get().to_string(),
        PictureId::Preview(preview) => format!("preview-{}", preview.as_str()),
    }
}

/// Key of a picture of a GIF of the library in the cache: identifiers are
/// each server's own.
pub(crate) fn gif_key(part: Part, server: ServerId, gif: &GifId) -> SharedString {
    let part = match part {
        Part::Thumbnail => "thumbnail",
        Part::Animation | Part::Whole => "animation",
    };
    SharedString::from(format!("disvoice-gif/{server}/{part}/{}", gif.as_str()))
}

/// Key of the thumbnail of a draft file in the cache: draft identifiers
/// are unique across servers and channels.
pub(crate) fn draft_key(file: DraftFileId) -> SharedString {
    SharedString::from(format!("disvoice-draft/{file:?}"))
}

/// Image of the cache for `key`, fitted in its box as `fit` says.
pub(crate) fn cached(
    key: SharedString,
    cache: &gpui::Entity<PictureCache>,
    fit: ObjectFit,
) -> gpui::Img {
    img(ImageSource::Resource(Resource::Embedded(key)))
        .image_cache(cache)
        .object_fit(fit)
        .size_full()
}

/// The bytes of the pictures of a screen, offered to the cache: the
/// profile pictures in memory (F300), the thumbnails received or of the
/// draft, the GIF under the pointer, the image of the viewer.
pub(crate) fn sources(view: &AppView) -> HashMap<SharedString, Source> {
    let mut sources = HashMap::new();
    photo_sources(view, &mut sources);
    gif_sources(view, &mut sources);
    super::profile::preview_source(view, &mut sources);
    super::server_photo::preview_source(view, &mut sources);
    let MainView::Server(server) = &view.main else {
        return sources;
    };
    let Some(chat) = server.chat() else {
        return sources;
    };
    draft_sources(chat, &mut sources);
    thread_sources(chat, &mut sources);
    super::link_preview::card_sources(chat, &mut sources);
    if let Some(viewer) = &chat.viewer
        && let WholeView::Ready(bytes) = &viewer.picture
    {
        let kind = match viewer.motion {
            PictureMotion::Still => SourceKind::Still(PictureUse::Viewer),
            PictureMotion::Animated => SourceKind::Animated(PictureUse::Viewer),
        };
        let source = Source {
            bytes: bytes.clone(),
            kind,
        };
        sources.insert(whole_key(viewer), source);
    }
    sources
}

/// The thumbnails of the thread's images, attached or of a direct link,
/// and the GIFs that play there.
fn thread_sources(chat: &ChatView, sources: &mut HashMap<SharedString, Source>) {
    let pictures = chat.messages.iter().flat_map(thread_pictures);
    for picture in pictures {
        if let ThumbnailView::Ready(bytes) = &picture.thumbnail {
            let kind = SourceKind::Still(PictureUse::Thumbnail);
            let source = Source {
                bytes: bytes.clone(),
                kind,
            };
            sources.insert(
                key(Part::Thumbnail, picture.server, &picture.picture),
                source,
            );
        }
        if let Some(bytes) = &picture.animation {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Animated(PictureUse::Thumbnail),
            };
            sources.insert(
                key(Part::Animation, picture.server, &picture.picture),
                source,
            );
        }
    }
}

/// The images a message draws in the box of the thread's images: its
/// attached ones, then the image of its direct link (F386).
fn thread_pictures(message: &MessageView) -> impl Iterator<Item = &PictureView> {
    let link = match &message.link_preview {
        Some(LinkPreviewView::Image(image)) => Some(&image.image),
        Some(LinkPreviewView::Card(_)) | None => None,
    };
    message.attachments.pictures.iter().chain(link)
}

/// The profile pictures in memory (F300), each decoded at the size an
/// avatar asks for.
fn photo_sources(view: &AppView, sources: &mut HashMap<SharedString, Source>) {
    for (photo, bytes) in &view.photos {
        let source = Source {
            bytes: bytes.clone(),
            kind: SourceKind::Photo,
        };
        sources.insert(SharedString::from(photo.as_str().to_owned()), source);
    }
}

/// The thumbnails of the draft's images (F235), drawn above the composer.
fn draft_sources(chat: &ChatView, sources: &mut HashMap<SharedString, Source>) {
    for file in &chat.composer.files.draft {
        if let Some(bytes) = &file.thumbnail {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Still(PictureUse::Thumbnail),
            };
            sources.insert(draft_key(file.id), source);
        }
    }
}

/// The GIFs shown by the picker or the admin menu (F250, F251): their
/// fixed thumbnails, and the one playing under the pointer.
fn gif_sources(view: &AppView, sources: &mut HashMap<SharedString, Source>) {
    let picker = match &view.main {
        MainView::Server(server) => server
            .chat()
            .and_then(|chat| chat.picker.as_ref())
            .and_then(|picker| picker.gifs.as_ref())
            .map(|gifs| &gifs.list),
        _ => None,
    };
    let admin = match &view.modal {
        Some(ModalView::Admin(admin)) => admin.gifs.as_ref().and_then(|gifs| gifs.list.as_ref()),
        _ => None,
    };
    let cells = [picker, admin]
        .into_iter()
        .flatten()
        .filter_map(|list| match &list.body {
            GifListBody::Cells(cells) => Some(cells),
            GifListBody::Empty(_) => None,
        })
        .flatten();
    for cell in cells {
        if let ThumbnailView::Ready(bytes) = &cell.thumbnail {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Still(PictureUse::Thumbnail),
            };
            sources.insert(gif_key(Part::Thumbnail, cell.server, &cell.gif), source);
        }
        if let Some(bytes) = &cell.animation {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Animated(PictureUse::Thumbnail),
            };
            sources.insert(gif_key(Part::Animation, cell.server, &cell.gif), source);
        }
    }
}

/// Key of the whole image of the viewer.
pub(crate) fn whole_key(viewer: &ImageViewerView) -> SharedString {
    key(Part::Whole, viewer.server, &viewer.shown)
}

/// Images then cards of a message; nothing without files.
pub(crate) fn render(files: &AttachmentsView, ctx: &Painter<'_>) -> Option<Div> {
    if files.pictures.is_empty() && files.cards.is_empty() {
        return None;
    }
    let t = ctx.theme;
    Some(
        div()
            .flex()
            .flex_col()
            .gap(t.space.sm)
            .pt(t.space.xs)
            .when(!files.pictures.is_empty(), |column| {
                column.child(row(&files.pictures, ctx))
            })
            .children(files.cards.iter().map(|file| card(file, ctx))),
    )
}

/// The box of the thread's images (F240): a row that wraps.
pub(crate) fn row(pictures: &[PictureView], ctx: &Painter<'_>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(ctx.theme.space.sm)
        .children(pictures.iter().map(|shown| picture(shown, ctx)))
}

/// A thumbnail in its reserved box: empty until it arrives, its name and
/// "Picture unavailable" if it cannot come. A GIF under the pointer plays
/// over its still thumbnail, which shows until its first frame is ready.
fn picture(shown: &PictureView, ctx: &Painter<'_>) -> AnyElement {
    let t = ctx.theme;
    ctx.near.saw(shown.picture.clone());
    let playing = shown.animation.as_ref().map(|_| {
        let playing = key(Part::Animation, shown.server, &shown.picture);
        div()
            .absolute()
            .inset_0()
            .child(cached(playing, ctx.pictures, ObjectFit::Contain))
    });
    // Only an attached GIF plays under the pointer (F241).
    let gif = shown
        .picture
        .file()
        .filter(|_| shown.motion == PictureMotion::Animated);
    let (intents, near) = (ctx.intents.clone(), ctx.near.clone());
    div()
        .id(SharedString::from(format!(
            "picture-{}",
            name(&shown.picture)
        )))
        .w(px(shown.width as f32))
        .h(px(shown.height as f32))
        .flex_none()
        .overflow_hidden()
        .rounded(t.radius.md)
        .bg(t.color.field)
        .relative()
        .cursor_pointer()
        .on_click(ctx.intents.on_click_here(shown.open.clone()))
        .when_some(gif, |frame, file| {
            frame.on_hover(move |hovered, _, cx| near.hover(file, *hovered, &intents, cx))
        })
        .child(still(shown, ctx))
        .children(playing)
        .into_any_element()
}

/// The still thumbnail, or what stands for it.
fn still(shown: &PictureView, ctx: &Painter<'_>) -> AnyElement {
    match &shown.thumbnail {
        ThumbnailView::Ready(_) => {
            let missing = SharedString::from(shown.name.clone());
            let thumbnail = key(Part::Thumbnail, shown.server, &shown.picture);
            cached(thumbnail, ctx.pictures, ObjectFit::Contain)
                .with_fallback(move || missing.clone().into_any_element())
                .into_any_element()
        }
        ThumbnailView::Waiting => gpui::Empty.into_any_element(),
        ThumbnailView::Missing(label) => unavailable(&shown.name, label, ctx.theme),
    }
}

fn unavailable(name: &str, label: &str, t: &Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space.xs)
        .p(t.space.sm)
        .text_size(t.text.sm)
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_color(t.color.text)
                .child(SharedString::from(name.to_owned())),
        )
        .child(
            div()
                .text_color(t.color.muted)
                .child(SharedString::from(label.to_owned())),
        )
        .into_any_element()
}
