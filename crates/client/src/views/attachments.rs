//! Files of a message (F240 to F243, F246): its images in a row that
//! wraps, each in the box the model reserved, then its other files as
//! cards with "Download", the progress and "Cancel". A GIF shows its fixed
//! thumbnail and plays only under the pointer (F241). Every image goes
//! through the window's picture cache; nothing here decodes.

pub(crate) mod cache;
mod near;

use std::collections::HashMap;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppView, AttachmentsView, ChatView, DownloadStage, DraftFileId, FileId, FilesIntent, GifId,
    GifListBody, ImageViewerView, Intent, MainView, MessageFileView, ModalView, PictureMotion,
    PictureUse, PictureView, ThumbnailView, WholeView,
};
use disvoice_client_core::i18n::TransferLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, ImageSource, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Resource, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, div, img, px, relative,
};

pub(crate) use cache::PictureCache;
use cache::{Source, SourceKind};
pub(crate) use near::NearPictures;

use super::controls::chip;
use super::message::Painter;
use crate::theme::Theme;

/// Height of a download's progress bar.
const BAR_HEIGHT: f32 = 4.0;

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

/// Key of a picture in the cache: file numbers are each server's own.
pub(crate) fn key(part: Part, server: ServerId, file: FileId) -> SharedString {
    let part = match part {
        Part::Thumbnail => "thumbnail",
        Part::Animation => "animation",
        Part::Whole => "whole",
    };
    SharedString::from(format!("disvoice-picture/{server}/{part}/{}", file.get()))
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
/// thumbnails received or of the draft, the GIF under the pointer, the
/// image of the viewer.
pub(crate) fn sources(view: &AppView) -> HashMap<SharedString, Source> {
    let mut sources = HashMap::new();
    gif_sources(view, &mut sources);
    let MainView::Server(server) = &view.main else {
        return sources;
    };
    let Some(chat) = server.chat() else {
        return sources;
    };
    draft_sources(chat, &mut sources);
    let pictures = chat
        .messages
        .iter()
        .flat_map(|message| &message.attachments.pictures);
    for picture in pictures {
        if let ThumbnailView::Ready(bytes) = &picture.thumbnail {
            let kind = SourceKind::Still(PictureUse::Thumbnail);
            let source = Source {
                bytes: bytes.clone(),
                kind,
            };
            sources.insert(key(Part::Thumbnail, picture.server, picture.file), source);
        }
        if let Some(bytes) = &picture.animation {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Animated(PictureUse::Thumbnail),
            };
            sources.insert(key(Part::Animation, picture.server, picture.file), source);
        }
    }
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
        sources.insert(key(Part::Whole, viewer.server, viewer.file), source);
    }
    sources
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
    key(Part::Whole, viewer.server, viewer.file)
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
                column.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(t.space.sm)
                        .children(files.pictures.iter().map(|shown| picture(shown, ctx))),
                )
            })
            .children(files.cards.iter().map(|file| card(file, ctx))),
    )
}

/// A thumbnail in its reserved box: empty until it arrives, its name and
/// "Picture unavailable" if it cannot come. A GIF under the pointer plays
/// over its still thumbnail, which shows until its first frame is ready.
fn picture(shown: &PictureView, ctx: &Painter<'_>) -> AnyElement {
    let t = ctx.theme;
    ctx.near.saw(shown.file);
    let playing = shown.animation.as_ref().map(|_| {
        let playing = key(Part::Animation, shown.server, shown.file);
        div()
            .absolute()
            .inset_0()
            .child(cached(playing, ctx.pictures, ObjectFit::Contain))
    });
    let file = shown.file;
    let (intents, near) = (ctx.intents.clone(), ctx.near.clone());
    div()
        .id(SharedString::from(format!("picture-{}", file.get())))
        .w(px(shown.width as f32))
        .h(px(shown.height as f32))
        .flex_none()
        .overflow_hidden()
        .rounded(t.radius.md)
        .bg(t.color.field)
        .relative()
        .cursor_pointer()
        .on_click(ctx.intents.on_click_here(shown.open.clone()))
        .when(shown.motion == PictureMotion::Animated, |frame| {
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
            let thumbnail = key(Part::Thumbnail, shown.server, shown.file);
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

/// Card of a file (F243): name and size, then "Download", its progress
/// and "Cancel", or "Downloaded: name".
fn card(file: &MessageFileView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let stage = file.download.as_ref().map(|download| download.stage);
    let detail = match &file.download {
        Some(download) => match download.stage {
            DownloadStage::Running | DownloadStage::Done => download.detail.clone(),
            DownloadStage::Failed => file.size.clone(),
        },
        None => file.size.clone(),
    };
    let bar = file
        .download
        .as_ref()
        .filter(|download| download.stage == DownloadStage::Running)
        .map(|download| bar(download.permille, t));
    div()
        .w(t.pictures.card_width)
        .max_w_full()
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(t.color.divider)
        .bg(t.color.card)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(t.space.hair)
                .text_size(t.text.sm)
                .child(line(&file.name, t.color.text))
                .child(line(&detail, t.color.muted))
                .children(bar),
        )
        .children(card_action(file.file, stage, ctx))
}

fn line(text: &str, color: gpui::Hsla) -> Div {
    div()
        .truncate()
        .text_color(color)
        .child(SharedString::from(text.to_owned()))
}

/// "Cancel" while it comes, nothing once written, otherwise "Download".
fn card_action(
    file: FileId,
    stage: Option<DownloadStage>,
    ctx: &Painter<'_>,
) -> Option<gpui::Stateful<Div>> {
    let id = file.get();
    let (name, label, intent) = match stage {
        Some(DownloadStage::Running) => (
            format!("cancel-download-{id}"),
            TransferLabel::Cancel,
            FilesIntent::CancelDownload(file),
        ),
        Some(DownloadStage::Done) => return None,
        Some(DownloadStage::Failed) | None => (
            format!("download-{id}"),
            TransferLabel::Download,
            FilesIntent::Download(file),
        ),
    };
    let click = ctx.intents.on_click_here(Intent::Files(intent));
    Some(chip(
        SharedString::from(name),
        label.text(ctx.lang),
        false,
        Some(click),
        ctx.theme,
    ))
}

/// Progress bar of a download, `permille` filled.
pub(crate) fn bar(permille: u16, t: &Theme) -> Div {
    div()
        .h(px(BAR_HEIGHT))
        .w_full()
        .rounded(t.radius.sm)
        .bg(t.color.field)
        .child(
            div()
                .h_full()
                .w(relative(f32::from(permille) / 1000.0))
                .rounded(t.radius.sm)
                .bg(t.color.solid),
        )
}
