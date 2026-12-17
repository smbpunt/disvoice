//! Files above the composer (F235 to F238): the files of the draft with
//! "Remove", the sends in progress with a bar per file and "Cancel", the
//! files of the message being edited with "Remove"; and the "+" button
//! (F266), drawn by the composer beside the emoji button, that opens the
//! system picker. A paste of an image (F235) is caught here before the
//! field.
//! Every rule (right, count, size) lives in `client-core` and the server.
//! The thumbnail of an image of the draft goes through the window's
//! picture cache, like those of the thread: it leaves the cache once the
//! file is removed or sent, as no draw asks for it any more.

use disvoice_client_core::app::{
    Attachable, ComposerFilesView, DraftFileView, EditFileView, FilesIntent, Intent,
    OutgoingFileView, OutgoingView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ClipboardEntry, Div, ExternalPaths, IntoElement, ObjectFit,
    ParentElement as _, PathPromptOptions, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px, relative,
};

use super::Ctx;
use super::attachments::{cached, draft_key};
use super::controls::{chip, tool_button};
use crate::icons;
use crate::intents::Intents;
use crate::keys::Paste;
use crate::theme::Theme;

/// Height of a send's progress bar.
const BAR_HEIGHT: f32 = 4.0;
/// Widest a file tile gets, its name truncated beyond.
const TILE_MAX_WIDTH: f32 = 320.0;
/// Side of the box of a draft image's thumbnail, which fits inside it.
const THUMBNAIL_SIDE: f32 = 48.0;

/// The files around the composer; nothing when there are none.
pub(crate) fn render(files: &ComposerFilesView, ctx: &Ctx) -> Option<Div> {
    if files.draft.is_empty() && files.sending.is_empty() && files.editing.is_empty() {
        return None;
    }
    let t = ctx.theme;
    Some(
        div()
            .flex()
            .flex_col()
            .gap(t.space.xs)
            .children(files.sending.iter().map(|send| outgoing(send, ctx)))
            .children(files.editing.iter().map(|file| editing(file, ctx)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(t.space.sm)
                    .children(files.draft.iter().map(|file| draft(file, ctx))),
            ),
    )
}

/// "+" (F266): the system picker, several files at once; "Attach" in its
/// tooltip. Only where I may send files (the model says so).
pub(crate) fn attach_button(label: &str, ctx: &Ctx) -> impl IntoElement {
    tool_button("composer-attach", icons::PLUS, label, ctx.theme)
        .on_click(pick_files(ctx.intents.clone()))
}

fn pick_files(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        cx.stop_propagation();
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await {
                intents.send(attach_paths(paths));
            }
        })
        .detach();
    }
}

fn attach_paths(paths: Vec<std::path::PathBuf>) -> Intent {
    Intent::Files(FilesIntent::Attach(
        paths.into_iter().map(Attachable::Path).collect(),
    ))
}

/// Files dropped on the chat (F235).
pub(crate) fn on_drop(intents: Intents) -> impl Fn(&ExternalPaths, &mut Window, &mut App) {
    move |dropped, _, _| intents.send(attach_paths(dropped.paths().to_vec()))
}

/// Paste in the composer: an image of the clipboard is attached (F235),
/// anything else goes on to the field.
pub(crate) fn on_paste(intents: Intents) -> impl Fn(&Paste, &mut Window, &mut App) {
    move |_, _, cx| {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let images: Vec<Attachable> = item
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                ClipboardEntry::Image(image) => Some(Attachable::pasted_image(
                    image.format.mime_type(),
                    image.bytes.clone(),
                )),
                ClipboardEntry::String(_) => None,
            })
            .collect();
        if !images.is_empty() {
            cx.stop_propagation();
            intents.send(Intent::Files(FilesIntent::Attach(images)));
        }
    }
}

/// A file of the draft: thumbnail of an image (F235), name, size or
/// "Preparing…", "Remove".
fn draft(file: &DraftFileView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let remove = Intent::Files(FilesIntent::Remove(file.id));
    let thumbnail = file.thumbnail.as_ref().map(|_| {
        div()
            .size(px(THUMBNAIL_SIDE))
            .flex_none()
            .overflow_hidden()
            .rounded(t.radius.sm)
            .bg(t.color.field)
            .child(cached(draft_key(file.id), ctx.pictures, ObjectFit::Contain))
    });
    tile(t)
        .children(thumbnail)
        .child(label(&file.name, &file.detail, t))
        .child(chip(
            SharedString::from(format!("draft-file-{:?}", file.id)),
            file.remove.clone(),
            false,
            Some(ctx.intents.on_click_here(remove)),
            t,
        ))
}

/// A send in progress: a bar per file, "Cancel" while it can be.
fn outgoing(send: &OutgoingView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let cancel = send.cancel.as_ref().map(|label| {
        let intent = Intent::Files(FilesIntent::CancelSend(send.id));
        chip(
            SharedString::from(format!("cancel-send-{:?}", send.id)),
            label.clone(),
            false,
            Some(ctx.intents.on_click_here(intent)),
            t,
        )
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(t.space.xs)
                .children(send.files.iter().map(|file| progress(file, t))),
        )
        .children(cancel)
}

fn progress(file: &OutgoingFileView, t: &Theme) -> Div {
    let filled = relative(f32::from(file.permille) / 1000.0);
    div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .child(label(&file.name, &file.detail, t))
        .child(
            div()
                .h(px(BAR_HEIGHT))
                .w_full()
                .rounded(t.radius.sm)
                .bg(t.color.field)
                .child(
                    div()
                        .h_full()
                        .w(filled)
                        .rounded(t.radius.sm)
                        .bg(t.color.solid),
                ),
        )
}

/// A file of the message being edited, with "Remove" (F238).
fn editing(file: &EditFileView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let remove = Intent::Files(FilesIntent::RemoveFromMessage(file.id));
    tile(t)
        .child(
            div()
                .text_size(t.text.sm)
                .text_color(t.color.text)
                .truncate()
                .child(SharedString::from(file.name.clone())),
        )
        .child(chip(
            SharedString::from(format!("edit-file-{}", file.id.get())),
            file.remove.clone(),
            false,
            Some(ctx.intents.on_click_here(remove)),
            t,
        ))
}

fn tile(t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(t.color.divider)
        .max_w(px(TILE_MAX_WIDTH))
}

fn label(name: &str, detail: &str, t: &Theme) -> Div {
    div()
        .min_w_0()
        .flex()
        .gap(t.space.sm)
        .text_size(t.text.sm)
        .child(
            div()
                .truncate()
                .text_color(t.color.text)
                .child(SharedString::from(name.to_owned())),
        )
        .child(
            div()
                .flex_none()
                .text_color(t.color.muted)
                .when(!detail.is_empty(), |el| {
                    el.child(SharedString::from(detail.to_owned()))
                }),
        )
}
