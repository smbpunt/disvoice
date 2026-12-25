//! Picture part of the "Profile" tab (F297, F298, F300, F302): my picture
//! or my initials, or the preview of the chosen picture, prepared by the
//! model, all through the one avatar; the system picker
//! to choose a file; "Save", "Cancel", « Retirer la photo » and its small
//! box « Retirer la photo ? » (F377). Nothing here reads or decodes the
//! file: the cache draws the prepared bytes.

use std::collections::HashMap;

use disvoice_client_core::app::{
    AppView, Intent, ModalView, MyProfileView, PhotoKey, PhotoStageView, PhotoView, ProfileIntent,
    RemovalQuestionView, SettingsView,
};
use disvoice_client_core::i18n::{CommonLabel, ProfileLabel};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div,
};

use super::super::Ctx;
use super::super::attachments::cache::{Source, SourceKind};
use super::super::modals::buttons;
use super::super::widgets::{AvatarSize, ButtonKind, Face, avatar, button, caption, error_text};
use super::{group, part_state};
use crate::intents::Intents;

/// The picture part.
pub(super) fn render(view: &PhotoView, face: Face<'_>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    let picture = avatar(face, size, ctx.pictures, t);
    let said = match &view.stage {
        PhotoStageView::Idle => None,
        PhotoStageView::Preparing => Some(caption(ProfileLabel::Preparing.text(ctx.lang), t)),
        PhotoStageView::Refused(why) => error_text(Some(why), t),
        PhotoStageView::Preview { .. } => match &view.hidden {
            Some(_) => None,
            None => Some(caption(ProfileLabel::PreviewHint.text(ctx.lang), t)),
        },
    };
    group(ProfileLabel::Photo.text(ctx.lang), ctx).child(
        div()
            .flex()
            .items_center()
            .gap(t.space.xl)
            .child(picture)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(t.space.sm)
                    .children(view.hidden.as_ref().map(|line| caption(line, t)))
                    .children(said)
                    .child(actions(view, ctx))
                    .children(view.removal.as_ref().map(|question| removal(question, ctx)))
                    .children(part_state(&view.state, ctx))
                    .children(view.blocked.as_ref().map(|why| caption(why, t))),
            ),
    )
}

/// « Retirer la photo ? » with « Annuler » and « Retirer »; Escape
/// cancels too (F377).
fn removal(question: &RemovalQuestionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let cancel = Intent::Profile(ProfileIntent::CancelRemovePhoto);
    let remove = Intent::Profile(ProfileIntent::ConfirmRemovePhoto);
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.card)
        .child(SharedString::from(question.question.clone()))
        .child(
            buttons(t)
                .mt_0()
                .justify_start()
                .child(button(
                    "profile-photo-removal-cancel",
                    question.cancel.clone(),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(cancel)),
                    t,
                ))
                .child(button(
                    "profile-photo-removal-confirm",
                    question.remove.clone(),
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(remove)),
                    t,
                )),
        )
}

/// "Choose a picture…", then "Save" and "Cancel" of a preview, and
/// « Retirer la photo » when the server holds one.
fn actions(view: &PhotoView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let busy = view.state == disvoice_client_core::app::PartView::Saving;
    let on = |intent| (!busy).then(|| ctx.intents.on_click(Intent::Profile(intent)));
    let row = buttons(t).mt_0().justify_start().flex_wrap();
    if matches!(view.stage, PhotoStageView::Preview { .. }) {
        return row
            .child(button(
                "profile-photo-cancel",
                CommonLabel::Cancel.text(ctx.lang),
                ButtonKind::Secondary,
                on(ProfileIntent::CancelPhoto),
                t,
            ))
            .child(button(
                "profile-photo-save",
                ProfileLabel::Save.text(ctx.lang),
                ButtonKind::Primary,
                if view.blocked.is_some() {
                    None
                } else {
                    on(ProfileIntent::SavePhoto)
                },
                t,
            ));
    }
    let preparing = view.stage == PhotoStageView::Preparing;
    let row = row.child(button(
        "profile-photo-choose",
        ProfileLabel::ChoosePhoto.text(ctx.lang),
        ButtonKind::Secondary,
        (!busy && !preparing).then(|| {
            pick_file(ctx.intents.clone(), |path| {
                Intent::Profile(ProfileIntent::PhotoChosen(path))
            })
        }),
        t,
    ));
    row.children((view.has_photo && view.removal.is_none()).then(|| {
        button(
            "profile-photo-remove",
            ProfileLabel::RemovePhoto.text(ctx.lang),
            ButtonKind::Danger,
            on(ProfileIntent::RemovePhoto),
            t,
        )
    }))
}

/// System picker of one file, sent as `chosen`; the model prepares and
/// judges it. Also for the picture of the server (F361) and a theme (F503,
/// F506).
pub(crate) fn pick_file(
    intents: Intents,
    chosen: impl Fn(std::path::PathBuf) -> Intent + Clone + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let (intents, chosen) = (intents.clone(), chosen.clone());
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                intents.send(chosen(path));
            }
        })
        .detach();
    }
}

/// The bytes of the previewed picture, offered to the cache.
pub(crate) fn preview_source(view: &AppView, sources: &mut HashMap<SharedString, Source>) {
    let Some(ModalView::Settings(settings)) = &view.modal else {
        return;
    };
    let SettingsView::Profile(profile) = settings.as_ref() else {
        return;
    };
    let parts = profile.mine.as_ref().and_then(MyProfileView::parts);
    // Pictures hidden on this device: no preview either (F301).
    let photo = parts
        .and_then(|parts| parts.photo.as_ref())
        .filter(|photo| photo.hidden.is_none());
    if let Some(PhotoStageView::Preview { key, bytes }) = photo.map(|photo| &photo.stage) {
        let source = Source {
            bytes: bytes.clone(),
            kind: SourceKind::Photo,
        };
        let key = PhotoKey::preview(*key);
        sources.insert(SharedString::from(key.as_str().to_owned()), source);
    }
}
