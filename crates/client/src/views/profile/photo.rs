//! Picture part of the "Profile" tab (F297, F298, F302): my initials, or the
//! preview of the chosen picture, prepared by the model; the system picker
//! to choose a file; "Save", "Cancel", "Remove my picture". Nothing here
//! reads or decodes the file: the cache draws the prepared bytes.

use std::collections::HashMap;

use disvoice_client_core::app::{
    AppView, Intent, ModalView, Monogram, MyProfileView, PhotoStageView, PhotoView, PictureUse,
    ProfileIntent, SettingsView,
};
use disvoice_client_core::i18n::{CommonLabel, ProfileLabel};
use gpui::{
    App, ClickEvent, Div, ObjectFit, ParentElement as _, PathPromptOptions, SharedString,
    Styled as _, Window, div,
};

use super::super::Ctx;
use super::super::attachments::cache::{Source, SourceKind};
use super::super::attachments::cached;
use super::super::modals::buttons;
use super::super::widgets::{ButtonKind, avatar, button, caption, error_text};
use super::{group, part_state};
use crate::intents::Intents;

/// The picture part.
pub(super) fn render(view: &PhotoView, monogram: &Monogram, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let picture = match &view.stage {
        PhotoStageView::Preview { key, .. } => div()
            .size(t.size.avatar_xl)
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .child(cached(preview_key(*key), ctx.pictures, ObjectFit::Cover)),
        PhotoStageView::Idle | PhotoStageView::Preparing | PhotoStageView::Refused(_) => {
            avatar(monogram, t.size.avatar_xl, t.text.avatar, t)
        }
    };
    let said = match &view.stage {
        PhotoStageView::Idle => None,
        PhotoStageView::Preparing => Some(caption(ProfileLabel::Preparing.text(ctx.lang), t)),
        PhotoStageView::Refused(why) => error_text(Some(why), t),
        PhotoStageView::Preview { .. } => {
            Some(caption(ProfileLabel::PreviewHint.text(ctx.lang), t))
        }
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
                    .children(said)
                    .child(actions(view, ctx))
                    .children(part_state(&view.state, ctx))
                    .children(view.blocked.as_ref().map(|why| caption(why, t))),
            ),
    )
}

/// "Choose a picture…", then "Save" and "Cancel" of a preview, and
/// "Remove my picture" when the server holds one.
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
        (!busy && !preparing).then(|| pick_photo(ctx.intents.clone())),
        t,
    ));
    row.children(view.has_photo.then(|| {
        button(
            "profile-photo-remove",
            ProfileLabel::RemovePhoto.text(ctx.lang),
            ButtonKind::Danger,
            on(ProfileIntent::RemovePhoto),
            t,
        )
    }))
}

/// System picker of one file; the model prepares and judges it.
fn pick_photo(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                intents.send(Intent::Profile(ProfileIntent::PhotoChosen(path)));
            }
        })
        .detach();
    }
}

/// Key of a preview in the picture cache: new for each chosen picture.
fn preview_key(key: u64) -> SharedString {
    SharedString::from(format!("disvoice-profile-preview/{key}"))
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
    let photo = parts.and_then(|parts| parts.photo.as_ref());
    if let Some(PhotoStageView::Preview { key, bytes }) = photo.map(|photo| &photo.stage) {
        let source = Source {
            bytes: bytes.clone(),
            kind: SourceKind::Still(PictureUse::Thumbnail),
        };
        sources.insert(preview_key(*key), source);
    }
}
