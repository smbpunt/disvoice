//! The dialog « Photo du serveur » (F361, F362, F364, F377): the tile of
//! the server, drawn by the one tile, with the preview of the chosen
//! picture or the server's own; "Choose a picture…", "Save", "Cancel",
//! the trash of the picture (F570). Nothing here reads
//! or decodes the file: the model prepared it, the cache draws it.

use std::collections::HashMap;

use disvoice_client_core::app::{AppView, Intent, ModalView, ServerPhotoIntent, ServerPhotoView};
use disvoice_client_core::i18n::{CommonLabel, ServerPhotoLabel};
use gpui::{Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::attachments::cache::{Source, SourceKind};
use super::modals::{buttons, card};
use super::profile::pick_file;
use super::widgets::{
    AvatarSize, ButtonKind, Face, Look, button, caption, confirm, error_text, server_tile,
};
use crate::keys::SERVER_PHOTO;

/// The dialog; Tab goes round in it.
pub(super) fn render(view: &ServerPhotoView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    let tile = server_tile(
        Face::new(&view.monogram, view.photo.as_ref()),
        size,
        ctx.pictures,
        t,
    );
    card(ServerPhotoLabel::Title.text(ctx.lang), t)
        .key_context(SERVER_PHOTO)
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
                        .flex_1()
                        .min_w_0()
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

/// "Choose a picture…" and the trash, or "Cancel" and "Save"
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
    let trash = view.remove.as_ref();
    let trash = trash.map(|view| confirm(view, Look::Trash, ctx.intents, t));
    let chosen = |path| Intent::ServerPhoto(ServerPhotoIntent::Chosen(path));
    row.child(button(
        "server-photo-choose",
        ServerPhotoLabel::Choose.text(ctx.lang),
        ButtonKind::Secondary,
        view.choose.then(|| pick_file(ctx.intents.clone(), chosen)),
        t,
    ))
    .children(trash)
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
