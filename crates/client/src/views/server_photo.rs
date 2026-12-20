//! The dialog « Photo du serveur » (F361, F362, F364, F377): the tile of
//! the server, drawn by the one tile, with the preview of the chosen
//! picture or the server's own; "Choose a picture…", "Save", "Cancel",
//! "Remove the picture", then « Retirer la photo ? ». Nothing here reads
//! or decodes the file: the model prepared it, the cache draws it.

use std::collections::HashMap;

use disvoice_client_core::app::{AppView, Intent, ModalView, ServerPhotoIntent, ServerPhotoView};
use disvoice_client_core::i18n::{CommonLabel, ServerPhotoLabel};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::attachments::cache::{Source, SourceKind};
use super::modals::{buttons, card};
use super::profile::pick_photo;
use super::widgets::{AvatarSize, ButtonKind, Face, button, caption, error_text, server_tile};

/// The dialog, or « Retirer la photo ? » in its place.
pub(super) fn render(view: &ServerPhotoView, ctx: &Ctx) -> Div {
    if view.confirm.is_some() {
        return confirm(view, ctx);
    }
    let t = ctx.theme;
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    let tile = server_tile(
        Face::new(&view.monogram, view.photo.as_ref()),
        size,
        ctx.pictures,
        t,
    );
    card(ServerPhotoLabel::Title.text(ctx.lang), t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xl)
                .child(tile)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.space.sm)
                        .children(view.note.as_ref().map(|line| caption(line, t)))
                        .children(error_text(view.error.as_ref(), t))
                        .child(actions(view, ctx)),
                ),
        )
        .child(buttons(t).child(button(
            "server-photo-close",
            CommonLabel::Close.text(ctx.lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        )))
}

/// "Choose a picture…" and "Remove the picture", or "Cancel" and "Save"
/// of a preview.
fn actions(view: &ServerPhotoView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let on = |intent: &Option<Intent>| intent.clone().map(|intent| ctx.intents.on_click(intent));
    let row = buttons(t).mt_0().justify_start().flex_wrap();
    if view.cancel_preview.is_some() {
        return row
            .child(button(
                "server-photo-cancel",
                CommonLabel::Cancel.text(ctx.lang),
                ButtonKind::Secondary,
                on(&view.cancel_preview),
                t,
            ))
            .child(button(
                "server-photo-save",
                ServerPhotoLabel::Save.text(ctx.lang),
                ButtonKind::Primary,
                on(&view.save),
                t,
            ));
    }
    let chosen = |path| Intent::ServerPhoto(ServerPhotoIntent::Chosen(path));
    row.child(button(
        "server-photo-choose",
        ServerPhotoLabel::Choose.text(ctx.lang),
        ButtonKind::Secondary,
        view.choose.then(|| pick_photo(ctx.intents.clone(), chosen)),
        t,
    ))
    .children(view.remove.as_ref().map(|remove| {
        button(
            "server-photo-remove",
            ServerPhotoLabel::Remove.text(ctx.lang),
            ButtonKind::Danger,
            Some(ctx.intents.on_click(remove.clone())),
            t,
        )
    }))
}

/// « Retirer la photo ? »: "Cancel" (as Escape) and "Remove" (F377).
fn confirm(view: &ServerPhotoView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    card(ServerPhotoLabel::ConfirmTitle.text(ctx.lang), t).child(
        buttons(t)
            .child(button(
                "server-photo-confirm-cancel",
                CommonLabel::Cancel.text(ctx.lang),
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(Intent::Cancel)),
                t,
            ))
            .child(button(
                "server-photo-confirm-remove",
                ServerPhotoLabel::ConfirmRemove.text(ctx.lang),
                ButtonKind::Danger,
                view.confirm
                    .clone()
                    .map(|intent| ctx.intents.on_click(intent)),
                t,
            )),
    )
}

/// The bytes of the previewed picture of the server, offered to the cache.
pub(crate) fn preview_source(view: &AppView, sources: &mut HashMap<SharedString, Source>) {
    let Some(ModalView::ServerPhoto(dialog)) = &view.modal else {
        return;
    };
    if let (Some(key), Some(bytes)) = (&dialog.photo, &dialog.preview) {
        let source = Source {
            bytes: bytes.clone(),
            kind: SourceKind::Photo,
        };
        sources.insert(SharedString::from(key.as_str().to_owned()), source);
    }
}
